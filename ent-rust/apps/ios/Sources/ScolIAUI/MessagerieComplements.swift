#if os(iOS)
import ScolIACore
import SwiftUI

/// M12 : attente longue du flux tant que l'écran est au premier plan ; `releve` avance quand le contenu a changé.
struct SuivreFluxMessages: ViewModifier {
    let modele: AppModele
    let filId: String?
    @Binding var releve: Int
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        content.task(id: phase == .active) { @MainActor in
            guard phase == .active else { return }
            var curseur: String?
            while !Task.isCancelled {
                guard let client = modele.client else { return }
                var pause = MessagerieComplements.pauseFlux
                do {
                    let flux = try await client.fluxMessages(curseur)
                    if curseur != nil && MessagerieComplements.aRelire(flux, filOuvert: filId) { releve += 1 }
                    curseur = flux.curseur
                } catch ErreurApi.nonAuthentifie {
                    modele.sessionPerdue()
                    return
                } catch {
                    pause = MessagerieComplements.pauseEchec
                }
                try? await Task.sleep(nanoseconds: pause * 1_000_000_000)
            }
        }
    }
}

/// Charte de messagerie à accepter (MSG-129).
struct SectionCharte: View {
    let modele: AppModele
    @Binding var charte: CharteMessagerie?
    @State private var erreur: String?

    var body: some View {
        if let c = charte, !c.acceptee {
            Section("Charte de la messagerie") {
                Text(c.texte)
                if let e = erreur { MessageErreur(texte: e) }
                Button("J'accepte") {
                    Task { @MainActor in
                        erreur = nil
                        do {
                            try await modele.client!.accepterCharteMessagerie(c.version)
                            charte = CharteMessagerie(version: c.version, texte: c.texte, acceptee: true)
                        } catch ErreurApi.nonAuthentifie {
                            modele.sessionPerdue()
                        } catch {
                            erreur = error.localizedDescription
                        }
                    }
                }
                .accessibilityIdentifier("charte-accepter")
            }
        }
    }
}

/// Envoi limité par la direction : son message, et la demande de réexamen (une fois par 30 jours).
struct SectionRestriction: View {
    let modele: AppModele
    @State private var restriction: MaRestriction?
    @State private var demande = ""
    @State private var erreur: String?

    var body: some View {
        Group {
            if let r = restriction {
                Section("Vos envois sont limités") {
                    Text(r.information)
                    if let reponse = r.derniereReponse { Text("Réponse à votre demande : \(reponse)") }
                    if r.demandeEnAttente { Text("Votre demande de réexamen est en cours.") }
                    if r.peutDemander {
                        TextField("Votre demande de réexamen", text: $demande, axis: .vertical)
                        if let e = erreur { MessageErreur(texte: e) }
                        Button("Demander un réexamen") {
                            Task { @MainActor in
                                erreur = nil
                                do {
                                    try await modele.client!.demanderReexamen(demande.trimmingCharacters(in: .whitespacesAndNewlines))
                                    demande = ""
                                    await charger()
                                } catch ErreurApi.nonAuthentifie {
                                    modele.sessionPerdue()
                                } catch {
                                    erreur = error.localizedDescription
                                }
                            }
                        }
                        .disabled(demande.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                }
            }
        }
        .task { await charger() }
    }

    @MainActor private func charger() async {
        restriction = (try? await modele.client?.maRestriction()) ?? nil
    }
}

/// Mot de la famille à l'établissement (MSG-121), avec confirmation avant l'envoi.
struct EcranMotFamille: View {
    let modele: AppModele
    @State private var enfants: [EnfantFamille] = []
    @State private var eleve: String?
    @State private var objet = "information"
    @State private var corps = ""
    @State private var confirmer = false
    @State private var envoi = false
    @State private var info: String?
    @State private var erreur: String?

    var body: some View {
        Form {
            if let i = info { Text(i) }
            if let e = erreur { MessageErreur(texte: e) }
            Picker("Enfant", selection: $eleve) {
                ForEach(enfants) { Text($0.prenom).tag(Optional($0.id)) }
            }
            Picker("Objet", selection: $objet) {
                ForEach(MessagerieComplements.objetsMot, id: \.code) { Text($0.libelle).tag($0.code) }
            }
            TextField("Votre mot", text: $corps, axis: .vertical).lineLimit(3...10)
            BoutonDictee(saisie: $corps, max: 2000)
            Button("Envoyer") { confirmer = true }
                .disabled(eleve == nil || corps.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || envoi)
        }
        .navigationTitle("Mot à l'établissement")
        .task { @MainActor in
            do {
                enfants = try await modele.client!.enfantsMessagerie()
                if eleve == nil { eleve = enfants.first?.id }
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
        .confirmationDialog("Envoyer ce mot ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { envoyer() }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text(String(corps.prefix(300)))
        }
    }

    private func envoyer() {
        guard let id = eleve else { return }
        envoi = true
        info = nil
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            let texte = String(corps.prefix(2000)).trimmingCharacters(in: .whitespacesAndNewlines)
            let choisi = objet
            do {
                _ = try await modele.cles.executer("mot-famille:\(id):\(choisi):\(texte)") { (k: String) async throws -> Bool in
                    try await modele.client!.ecrireMotFamille(eleveId: id, objet: choisi, corps: texte, cle: k)
                    return true
                }
                corps = ""
                info = "Mot envoyé à l'établissement."
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Écriture discrète d'un élève (MSG-128). Absente quand aucune boîte n'est ouverte à ce geste.
struct SectionEcritureDiscrete: View {
    let modele: AppModele
    let boites: [BoiteDiscrete]
    @State private var choix: String?
    @State private var message = ""
    @State private var confirmer = false
    @State private var envoi = false
    @State private var info: String?
    @State private var erreur: String?

    var body: some View {
        if !boites.isEmpty {
            Section("Écrire en privé") {
                Text("Tes parents ne voient pas ce message.")
                Picker("À qui ?", selection: $choix) {
                    Text("Choisir").tag(String?.none)
                    ForEach(boites) { Text($0.libelle).tag(Optional($0.boiteId)) }
                }
                if let b = boites.first(where: { $0.boiteId == choix }) {
                    if let a = b.messageAccueil { Text(a).font(.footnote) }
                    if let u = b.bandeauUrgence, !u.isEmpty { Text(u).foregroundStyle(.red) }
                }
                TextField("Ton message", text: $message, axis: .vertical).lineLimit(3...10)
                BoutonDictee(saisie: $message, max: 5000)
                if let i = info { Text(i) }
                if let e = erreur { MessageErreur(texte: e) }
                Button("Envoyer en privé") { confirmer = true }
                    .disabled(choix == nil || message.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || envoi)
                    .confirmationDialog("Envoyer ce message ?", isPresented: $confirmer, titleVisibility: .visible) {
                        Button("Envoyer") { envoyer() }
                        Button("Annuler", role: .cancel) {}
                    } message: {
                        Text(String(message.prefix(300)))
                    }
            }
        }
    }

    private func envoyer() {
        guard let id = choix else { return }
        envoi = true
        info = nil
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            let texte = String(message.prefix(5000)).trimmingCharacters(in: .whitespacesAndNewlines)
            do {
                _ = try await modele.cles.executer("discret:\(id):\(texte)") { (k: String) async throws -> Bool in
                    try await modele.client!.ecrireDiscretement(boiteId: id, message: texte, cle: k)
                    return true
                }
                message = ""
                info = "Message envoyé. La réponse arrivera dans ta messagerie."
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Document du coffre joint à un message : ouvert en mémoire, le type est lu dans ses octets.
struct DocumentJoint: View {
    let modele: AppModele
    let carte: CarteDocument
    @State private var octets: Data?
    @State private var erreur: String?

    var body: some View {
        Group {
            if let o = octets {
                VisionneuseFichier(modele: modele, nom: carte.titre ?? "Document", mimeType: MessagerieComplements.typeDocument(o)) { o }
            } else if let e = erreur {
                Form { MessageErreur(texte: e) }
            } else {
                ProgressView("Ouverture du document…")
            }
        }
        .task { @MainActor in
            do {
                octets = try await modele.client!.octetsCarteDocument(carte.id)
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
