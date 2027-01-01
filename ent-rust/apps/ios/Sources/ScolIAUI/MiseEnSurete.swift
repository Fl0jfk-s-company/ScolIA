#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranMiseEnSurete = EcranDeclare(.miseEnSurete) { EcranMiseEnSurete(modele: $0.modele, passkey: $0.me.passkeyCount > 0) }

let ecranSignalerDanger = EcranDeclare(.signalerDanger) { EcranSignalerDanger(modele: $0.modele) }

/// Signal d'un témoin (AS10) : nature, lieu, confirmation.
struct EcranSignalerDanger: View {
    let modele: AppModele
    @State private var kind = "intrusion"
    @State private var lieu = ""
    @State private var aConfirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var info: String?
    @State private var consignes: [ConsignePpms] = []

    private var corps: SignalerDangerBody { SignalerDangerBody(kind: kind, lieu: lieu.trimmingCharacters(in: .whitespacesAndNewlines)) }

    var body: some View {
        Form {
            Section { Text("En cas d'urgence, appelez d'abord le 17, le 18 ou le 112.") }
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section {
                Picker("Nature", selection: $kind) {
                    ForEach(MiseEnSurete.kinds, id: \.self) { Text(MiseEnSurete.libelleKind($0)).tag($0) }
                }
                TextField("Lieu", text: $lieu)
                Button("Signaler", role: .destructive) { erreur = nil; info = nil; aConfirmer = true }
                    .disabled(envoi || !SignalerDanger.envoyable(corps))
            }
            if !consignes.isEmpty {
                Section("Consignes PPMS") {
                    ForEach(consignes) { c in
                        VStack(alignment: .leading) {
                            Text(c.titre).font(.headline)
                            Text(c.contenu)
                        }
                    }
                }
            }
        }
        // Lecture de confort : son échec ne doit jamais gêner le signalement.
        .task {
            // Sans réseau, la dernière copie s'affiche. La rubrique « évacuation » n'est jamais gardée (élèves désignables).
            if let l = try? await modele.client!.consignesPpms() {
                consignes = l
                let gardees = l.filter { $0.rubrique != "evacuation" }
                UserDefaults.standard.set(try? JSONEncoder().encode(gardees), forKey: "ppms_consignes")
            } else if let d = UserDefaults.standard.data(forKey: "ppms_consignes") {
                consignes = (try? JSONDecoder().decode([ConsignePpms].self, from: d)) ?? []
            }
        }
        .navigationTitle("Signaler un danger")
        .confirmationDialog("Signaler ce danger ?", isPresented: $aConfirmer, titleVisibility: .visible) {
            Button("Signaler", role: .destructive) { Task { await envoyer(corps) } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("La direction reçoit votre nom, la nature et le lieu.")
        }
    }

    @MainActor
    private func envoyer(_ b: SignalerDangerBody) async {
        envoi = true
        defer { envoi = false }
        do {
            try await modele.cles.executer(SignalerDanger.intention(b)) { (k: String) in try await modele.client!.signalerDanger(b, cle: k) }
            info = SignalerDanger.messageEnvoye
            lieu = ""
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = SignalerDanger.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct EtatAlerte {
    let alerte: AlerteSurete?
    let presents: PresentsAlerte?
}

/// Ce que la personne doit confirmer avant l'envoi.
private enum GesteSurete: Identifiable {
    case declencher(DeclencherAlerteBody)
    case lever(AlerteSurete)
    case pointer(PointageAlerteBody, String)

    var id: String {
        switch self {
        case .declencher(let b): return "d-\(b.kind)-\(b.exercice)"
        case .lever(let a): return "l-\(a.id)"
        case .pointer(let b, _): return "p-\(b.eleveId)-\(b.statut)"
        }
    }
}

/// Accueil et sûreté (socle 14, AC4a), miroir de `MiseEnSurete.kt` : déclencher une alerte (réelle ou exercice, jamais
/// confondus), voir qui est là, pointer les élèves « en sécurité » ou « manquant », lever. Le serveur décide de tout.
/// Lecture directe, aucune copie hors ligne ; chaque écriture passe par une confirmation ; noms lus un à un, en mémoire.
struct EcranMiseEnSurete: View {
    let modele: AppModele
    var passkey = false
    /// L'alerte que je viens de déclencher, tant que je n'ai pas confirmé ni choisi « Plus tard ».
    @State private var aConfirmer: String?
    @State private var rechargement = 0
    @State private var kind = MiseEnSurete.kinds[0]
    @State private var exercice = false
    @State private var geste: GesteSurete?
    @State private var envoi = false
    @State private var erreur: String?
    @State private var info: String?
    @State private var noms: [String: String] = [:]

    private static let maxNoms = 40

    var body: some View {
        Form {
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if passkey, let id = aConfirmer {
                Section {
                    EncartConfirmationAlerte(modele: modele, confirmer: { p in try await modele.client!.confirmerAlerte(id, preuve: p) }, fermer: { aConfirmer = nil })
                        .id(id)
                }
            }
            Chargeur(modele: modele, cle: "surete#\(rechargement)", charger: {
                let a = try await modele.client!.alerteOuverte()
                var p: PresentsAlerte?
                if a != nil {
                    do { p = try await modele.client!.presentsAlerte() } catch ErreurApi.refus(409, _) {
                        // Levée entre les deux lectures : l'état « aucune alerte » est alors le bon.
                        return direct(EtatAlerte(alerte: nil, presents: nil))
                    }
                }
                return direct(EtatAlerte(alerte: a, presents: p))
            }) { etat, recharger in
                if let alerte = etat.alerte {
                    Section {
                        Text("\(MiseEnSurete.titre(alerte)) depuis \(MiseEnSurete.heure(alerte.declencheeLe))").font(Academie.police(.headline))
                            .accessibilityAddTraits(.updatesFrequently)
                        if let p = etat.presents { Text(MiseEnSurete.resume(p)) }
                    }
                    if let p = etat.presents {
                        let ids = Array((p.aChercher ?? []).prefix(Self.maxNoms))
                        Section(ids.isEmpty ? "Liste à chercher vide" : "À chercher") {
                            if ids.isEmpty { Text(MiseEnSurete.messageListeVide(p)) }
                            ForEach(ids, id: \.self) { id in
                                let nom = MiseEnSurete.nomOuReference(id, noms[id])
                                VStack(alignment: .leading) {
                                    Text(nom)
                                    HStack {
                                        ForEach(MiseEnSurete.statutsPointage, id: \.self) { s in
                                            Button(MiseEnSurete.libelleStatut(s)) {
                                                erreur = nil
                                                geste = .pointer(PointageAlerteBody(eleveId: id, statut: s), nom)
                                            }.buttonStyle(.bordered).disabled(envoi)
                                        }
                                    }
                                }
                            }
                            if (p.aChercher ?? []).count > ids.count {
                                Text("Et \((p.aChercher ?? []).count - ids.count) autres : voir la liste complète sur le web.").font(Academie.police(.footnote))
                            }
                        }
                        .task(id: ids) { await chargerNoms(ids) }
                    }
                    Section {
                        Button("Lever l'alerte", role: .destructive) { erreur = nil; info = nil; geste = .lever(alerte) }.disabled(envoi)
                        Button("Actualiser") { recharger() }
                    }
                } else {
                    Section("Aucune alerte en cours") {
                        Picker("Nature", selection: $kind) {
                            ForEach(MiseEnSurete.kinds, id: \.self) { Text(MiseEnSurete.libelleKind($0)).tag($0) }
                        }
                        Toggle("Exercice (pas une alerte réelle)", isOn: $exercice)
                        Button(exercice ? "Lancer l'exercice" : "Déclencher l'alerte", role: exercice ? nil : .destructive) {
                            erreur = nil
                            info = nil
                            geste = .declencher(DeclencherAlerteBody(kind: kind, exercice: exercice))
                        }
                    }
                    Section { Button("Actualiser") { recharger() } }
                }
            }
        }
        .navigationTitle("Mise en sûreté")
        .masqueSiCapture()
        .confirmationDialog(titreConfirmation, isPresented: Binding(get: { geste != nil }, set: { if !$0 && !envoi { geste = nil } }), titleVisibility: .visible, presenting: geste) { g in
            Button(libelleBouton(g), role: boutonDestructif(g) ? .destructive : nil) { Task { await executer(g) } }
            Button("Annuler", role: .cancel) {}
        } message: { g in
            Text(texteConfirmation(g))
        }
    }

    private var titreConfirmation: String {
        switch geste {
        case .declencher(let b): return MiseEnSurete.questionDeclencher(b)
        case .lever: return "Lever l'alerte ?"
        case .pointer(let b, let nom): return "\(nom) : \(MiseEnSurete.libelleStatut(b.statut).lowercased()) ?"
        case nil: return ""
        }
    }

    private func texteConfirmation(_ g: GesteSurete) -> String {
        switch g {
        case .declencher(let b): return MiseEnSurete.avertissementDeclencher(b)
        case .lever(let a): return "\(MiseEnSurete.titre(a)). Une alerte levée ne se rouvre pas : il faudrait en déclencher une nouvelle."
        case .pointer: return "Le pointage est enregistré avec votre nom et l'heure."
        }
    }

    private func libelleBouton(_ g: GesteSurete) -> String {
        switch g {
        case .declencher(let b): return b.exercice ? "Lancer l'exercice" : "Déclencher"
        case .lever: return "Lever l'alerte"
        case .pointer(let b, _): return MiseEnSurete.libelleStatut(b.statut)
        }
    }

    private func boutonDestructif(_ g: GesteSurete) -> Bool {
        if case .declencher(let b) = g { return !b.exercice }
        return false
    }

    /// Les noms se lisent avec les droits de la personne ; sans droit, une référence courte s'affiche.
    @MainActor
    private func chargerNoms(_ ids: [String]) async {
        for id in ids where noms[id] == nil {
            if let f = try? await modele.client!.ficheEleve(id) { noms[id] = "\(f.prenom) \(f.nom)" }
        }
    }

    @MainActor
    private func executer(_ g: GesteSurete) async {
        envoi = true
        erreur = nil
        defer { envoi = false; geste = nil }
        do {
            switch g {
            case .declencher(let b):
                let a = try await modele.cles.executer(MiseEnSurete.intentionDeclencher(b), famille: MiseEnSurete.familleDeclencher) { (k: String) in try await modele.client!.declencherAlerte(b, cle: k) }
                info = MiseEnSurete.infoDeclenchee(a)
                aConfirmer = a.id
            case .lever(let a):
                _ = try await modele.cles.executer(MiseEnSurete.intentionLever(a.id)) { (k: String) in try await modele.client!.leverAlerte(a.id, cle: k) }
                info = "Alerte levée."
                aConfirmer = nil
                noms = [:]
            case .pointer(let b, let nom):
                try await modele.cles.executer(MiseEnSurete.intentionPointer(b), famille: MiseEnSurete.famillePointer(b)) { (k: String) in try await modele.client!.pointerAlerte(b, cle: k) }
                info = "\(nom) : \(MiseEnSurete.libelleStatut(b.statut).lowercased())."
            }
            rechargement += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = MiseEnSurete.messageCoupure
            rechargement += 1
        } catch {
            // « Une alerte est déjà ouverte », droit retiré : message du serveur, puis état relu.
            erreur = error.localizedDescription
            rechargement += 1
        }
    }
}
#endif
