#if os(iOS)
import ScolIACore
import SwiftUI

/// Écran du module (registre).
let ecranFilsClasse = EcranDeclare(.filsClasse) { EcranFilsClasse(modele: $0.modele, personnel: $0.me.role != "eleve") }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Exécute un geste et traduit les erreurs ; `false` : il n'a pas abouti (le message est passé à `surErreur`).
@MainActor
@discardableResult
private func geste(_ modele: AppModele, _ surErreur: (String) -> Void, _ bloc: () async throws -> Void) async -> Bool {
    do {
        try await bloc()
        return true
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
    } catch ErreurApi.horsLigne {
        surErreur(FilsClasse.messageCoupure)
    } catch is CancellationError {
    } catch {
        surErreur(error.localizedDescription)
    }
    return false
}

/// Liste des fils, ouverture par un adulte, fil (réponse, modération, sourdine, sortie). Rien n'est gardé hors ligne.
struct EcranFilsClasse: View {
    let modele: AppModele
    let personnel: Bool
    @State private var version = 0
    @State private var creation = false
    @State private var ouvert: String?

    var body: some View {
        List {
            if personnel {
                Section { Button("Ouvrir un fil") { creation = true } }
            }
            Section {
                Chargeur(modele: modele, cle: "fc-liste#\(version)", charger: { direct(try await modele.client!.fcFils()) }) { liste, recharger in
                    if liste.isEmpty { Text("Aucun fil de classe pour le moment.") }
                    ForEach(liste) { f in
                        Button { ouvert = f.id } label: {
                            Ligne(titre: f.titre, detail: FilsClasse.detailFil(f), droite: Collegues.libelleNonLus(f.nonLus))
                                .accessibilityElement(children: .combine)
                        }
                        .buttonStyle(.plain)
                    }
                    Button("Actualiser") { recharger() }
                }
            }
        }
        .navigationTitle("Fils de classe")
        .masqueSiCapture()
        .navigationDestination(item: $ouvert) { id in
            FilDeClasse(modele: modele, id: id).onDisappear { version += 1 }
        }
        .sheet(isPresented: $creation) {
            NavigationStack {
                OuvrirFilDeClasse(modele: modele) { id in creation = false; ouvert = id }
                    .toolbar { Button("Fermer") { creation = false } }
            }
            .masqueSiCapture()
        }
    }
}

private struct OuvrirFilDeClasse: View {
    let modele: AppModele
    let ouvrir: (String) -> Void
    @State private var classe: FcClasse?
    @State private var nature = "classe"
    @State private var titre = ""
    @State private var message = ""
    @State private var envoi = false
    @State private var erreur: String?

    private var existant: String? { classe.flatMap { nature == "delegues" ? $0.filDeleguesId : $0.filClasseId } }

    var body: some View {
        Form {
            Section("Classe") {
                Chargeur(modele: modele, cle: "fc-ouvrables", charger: { direct(try await modele.client!.fcOuvrables()) }) { liste, _ in
                    if liste.isEmpty { Text("Aucune classe pour laquelle vous pouvez ouvrir un fil.") }
                    ForEach(liste) { c in
                        Button {
                            classe = c
                        } label: {
                            HStack {
                                Text(c.libelle)
                                Spacer()
                                if classe?.classeId == c.classeId { Image(systemName: "checkmark").accessibilityHidden(true) }
                            }
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(classe?.classeId == c.classeId ? .isSelected : [])
                    }
                }
            }
            Section {
                Picker("Participants", selection: $nature) {
                    Text("Toute la classe").tag("classe")
                    Text("Les délégués").tag("delegues")
                }
                .pickerStyle(.segmented)
                if let e = existant {
                    Button("Ce fil est déjà ouvert : y aller") { ouvrir(e) }
                } else if let c = classe, nature == "delegues", c.delegues == 0 {
                    Text("Aucun délégué enregistré pour cette classe : seuls les adultes liront le fil.")
                }
                TextField("Titre (facultatif)", text: $titre)
                TextField("Premier message", text: $message, axis: .vertical).lineLimit(2...8)
            }
            Section {
                if let e = erreur { MessageErreur(texte: e) }
                Button("Ouvrir et envoyer") { Task { await creer() } }.disabled(envoi || classe == nil || existant != nil)
            }
        }
        .navigationTitle("Ouvrir un fil")
        .navigationBarTitleDisplayMode(.inline)
    }

    @MainActor
    private func creer() async {
        if let p = FilsClasse.erreurMessage(message) { erreur = p; return }
        guard let c = classe else { return }
        envoi = true
        erreur = nil
        let corps = FcOuvrirBody(classeId: c.classeId, nature: nature,
                                 titre: titre.trimmingCharacters(in: .whitespacesAndNewlines),
                                 message: message.trimmingCharacters(in: .whitespacesAndNewlines))
        await geste(modele, { erreur = $0 }) {
            let intention = "fil-classe-ouvrir:\(corps.classeId)\u{1F}\(corps.nature)\u{1F}\(corps.titre)\u{1F}\(corps.message)"
            let cree = try await modele.cles.executer(intention) { (k: String) in try await modele.client!.fcOuvrir(corps, cle: k) }
            ouvrir(cree.id)
        }
        envoi = false
    }
}

private struct FilDeClasse: View {
    let modele: AppModele
    let id: String
    @Environment(\.scenePhase) private var phase
    @State private var detail: FcDetail?
    @State private var messages: [FcMessage] = []
    @State private var releve = 0
    @State private var erreurLecture: String?
    @State private var erreur: String?
    @State private var texte = ""
    @State private var cle = UUID().uuidString.lowercased()
    @State private var envoi = false
    @State private var aSignaler: FcMessage?
    @State private var aRetirer: FcMessage?
    @State private var confirmerCloture = false

    var body: some View {
        List {
            if let e = erreurLecture { MessageErreur(texte: e) }
            if let d = detail {
                Section {
                    Text("\(FilsClasse.libelleNature(d.fil.nature)) \(d.fil.classe) · animé par \(d.fil.animateur)")
                        .font(Academie.police(.footnote))
                    Text(d.mention).font(Academie.police(.footnote))
                    Button(d.fil.muet ? "Réactiver les avis" : "Sourdine") { agir { try await modele.client!.fcSourdine(id, muet: !d.fil.muet) } }
                    if d.peutQuitter {
                        Button(d.fil.quitte ? "Revenir" : "Quitter le fil") { agir { try await modele.client!.fcPresence(id, quitte: !d.fil.quitte) } }
                    }
                    if d.peutModerer && !d.fil.clos {
                        Button(d.fil.reponsesOuvertes ? "Lecture seule" : "Autoriser les réponses") {
                            agir { try await modele.client!.fcReponses(id, ouvertes: !d.fil.reponsesOuvertes) }
                        }
                        Button("Clore le fil", role: .destructive) { confirmerCloture = true }
                    }
                }
                Section {
                    ForEach(messages) { m in bulle(m, d) }
                }
            } else if erreurLecture == nil {
                ProgressView().accessibilityLabel("Chargement")
            }
        }
        .safeAreaInset(edge: .bottom) { saisie }
        .navigationTitle(detail?.fil.titre ?? "Fil")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        // Relecture tant que le fil est affiché au premier plan.
        .task(id: "\(releve)#\(phase == .active)") { await relire() }
        .confirmationDialog("Clore ce fil ?", isPresented: $confirmerCloture, titleVisibility: .visible) {
            Button("Clore", role: .destructive) { agir { try await modele.client!.fcClore(id) } }
            Button("Annuler", role: .cancel) {}
        }
        .confirmationDialog("Retirer ce message ?", isPresented: Binding(get: { aRetirer != nil }, set: { if !$0 { aRetirer = nil } }),
                            titleVisibility: .visible, presenting: aRetirer) { m in
            Button("Retirer", role: .destructive) { agir { try await modele.client!.fcRetirer(m.id) } }
            Button("Annuler", role: .cancel) {}
        }
        .confirmationDialog("Signaler ce message", isPresented: Binding(get: { aSignaler != nil }, set: { if !$0 { aSignaler = nil } }),
                            titleVisibility: .visible, presenting: aSignaler) { m in
            ForEach(FilsClasse.motifs, id: \.code) { motif in
                Button(motif.libelle) { agir { try await modele.client!.fcSignaler(m.id, motif: motif.code) } }
            }
            Button("Annuler", role: .cancel) {}
        }
    }

    @ViewBuilder
    private func bulle(_ m: FcMessage, _ d: FcDetail) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text((m.deMoi ? "Moi" : m.auteur) + (m.auteurEleve ? " (élève)" : "") + " · " + Collegues.quand(m.creeLe))
                .font(Academie.police(.caption)).foregroundStyle(.secondary)
            Text(FilsClasse.texte(m))
            if !m.signalements.isEmpty {
                Text("Signalé : " + m.signalements.map(FilsClasse.libelleMotif).joined(separator: ", "))
                    .foregroundStyle(.red).font(Academie.police(.footnote))
            }
            HStack(spacing: 16) {
                if !m.retire && (d.peutModerer || m.deMoi) { Button("Retirer") { aRetirer = m } }
                if !m.retire && !m.deMoi { Button("Signaler") { aSignaler = m } }
                if !m.signalements.isEmpty {
                    Button(m.retire ? "Classer le signalement" : "Laisser le message") { agir { try await modele.client!.fcClasserSignalements(m.id) } }
                }
            }
            .font(Academie.police(.footnote))
            .buttonStyle(.borderless)
            .disabled(envoi)
        }
    }

    @ViewBuilder
    private var saisie: some View {
        if let d = detail {
            VStack(alignment: .leading, spacing: 8) {
                if let e = erreur { MessageErreur(texte: e) }
                if let raison = d.raisonLectureSeule {
                    Text(raison)
                } else {
                    TextField("Votre message", text: $texte, axis: .vertical).lineLimit(1...4).textFieldStyle(.roundedBorder)
                    Button("Envoyer") { envoyer() }
                        .buttonStyle(.borderedProminent)
                        .disabled(envoi || FilsClasse.erreurMessage(texte) != nil)
                }
            }
            .padding()
            .background(.bar)
        }
    }

    private func agir(_ bloc: @escaping @MainActor () async throws -> Void) {
        envoi = true
        erreur = nil
        Task { @MainActor in
            await geste(modele, { erreur = $0 }, bloc)
            envoi = false
            releve += 1
        }
    }

    private func envoyer() {
        let corps = FcNouveauMessage(id: cle, corps: texte.trimmingCharacters(in: .whitespacesAndNewlines))
        agir {
            _ = try await modele.cles.executer(FilsClasse.intentionEnvoi(fil: id, corps: corps.corps)) { (k: String) in
                try await modele.client!.fcEcrire(id, corps, cle: k)
            }
            texte = ""
            cle = UUID().uuidString.lowercased()
        }
    }

    @MainActor
    private func relire() async {
        guard phase == .active else { return }
        while !Task.isCancelled {
            await geste(modele, { erreurLecture = $0 }) {
                let d = try await modele.client!.fcDetail(id)
                detail = d
                if d.fil.quitte {
                    messages = []
                } else {
                    messages = try await modele.client!.fcMessages(id)
                    try await modele.client!.fcMarquerLu(id)
                }
                erreurLecture = nil
            }
            try? await Task.sleep(nanoseconds: FilsClasse.rafraichirSecondes * 1_000_000_000)
        }
    }
}
#endif
