#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

extension AppModele {
    /// Compte connecté, pour ne proposer corriger et retirer que sur ses propres messages.
    var monUserId: String? {
        if case .connecte(let me, _) = etat { return me.userId }
        return nil
    }
}

/// Sous la conversation : couper les avis et signaler (avec motif).
struct SectionGestesConversation: View {
    let modele: AppModele
    let filId: String
    let apres: () -> Void
    @State private var signaler = false
    @State private var info: String?
    @State private var erreur: String?

    var body: some View {
        Section {
            if let i = info { Text(i).accessibilityAddTraits(.updatesFrequently) }
            if let e = erreur { MessageErreur(texte: e) }
            Button("Couper les avis") { lancer("muet:\(filId):true") { k in
                try await modele.client!.muetConversation(filId, muet: true, cle: k)
                return "Vous ne recevrez plus d'avis pour cette conversation."
            } }
            Button("Réactiver les avis") { lancer("muet:\(filId):false") { k in
                try await modele.client!.muetConversation(filId, muet: false, cle: k)
                return "Les avis sont réactivés."
            } }
            Button("Signaler", role: .destructive) { signaler = true }
        }
        .confirmationDialog("Signaler cette conversation", isPresented: $signaler, titleVisibility: .visible) {
            ForEach(MessagerieGestes.motifs, id: \.code) { m in
                Button(m.libelle) { lancer("signaler:\(filId):\(m.code)", recharger: true) { k in
                    MessagerieGestes.annonceSignalement(try await modele.client!.signalerConversation(filId, motif: m.code, cle: k))
                } }
            }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text(MessagerieGestes.danger)
        }
    }

    private func lancer(_ intention: String, recharger: Bool = false, _ appel: @escaping (String) async throws -> String) {
        info = nil
        erreur = nil
        Task { @MainActor in
            do {
                info = try await modele.cles.executer(intention) { k in try await appel(k) }
                if recharger { apres() }
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Sous la conversation : où en est-elle (lecture, prise en charge), relancer, clore, « c'est réglé ».
struct SectionSuiviConversation: View {
    let modele: AppModele
    let filId: String
    let nbMessages: Int
    let apres: () -> Void
    @State private var suivi: SuiviFil?
    @State private var lecture: LectureFil?
    @State private var version = 0
    @State private var aConfirmer: String?
    @State private var info: String?
    @State private var erreur: String?

    var body: some View {
        Section {
            if let s = suivi {
                ForEach(phrasesSuivi(s, lecture), id: \.self) { Text($0).font(.footnote) }
                if let r = s.relanceeLe { Text("Relance envoyée le \(dateFr(r)).").font(.footnote) }
                if s.peutRelancer { Button("Relancer les non-lecteurs") { aConfirmer = "relance" } }
                if s.peutDireRegle { Button("Merci, c'est réglé") { aConfirmer = "regle" } }
                if s.peutClore { Button("Clore la conversation") { aConfirmer = "clore" } }
            }
            if let i = info { Text(i).accessibilityAddTraits(.updatesFrequently) }
            if let e = erreur { MessageErreur(texte: e) }
        }
        // Un échec de lecture laisse la conversation utilisable.
        .task(id: "\(filId)#\(nbMessages)#\(version)") {
            suivi = try? await modele.client!.suiviFil(filId)
            lecture = try? await modele.client!.lectureFil(filId)
        }
        .confirmationDialog(titre, isPresented: Binding(get: { aConfirmer != nil }, set: { if !$0 { aConfirmer = nil } }),
                            titleVisibility: .visible) {
            Button("Confirmer") { if let g = aConfirmer { lancer(g) } }
            Button("Annuler", role: .cancel) {}
        }
    }

    private var titre: String {
        switch aConfirmer {
        case "relance": return "Envoyer une seule relance aux personnes qui n'ont pas lu ?"
        case "regle": return "Dire que c'est réglé et fermer la conversation ?"
        default: return "Clore la conversation ?"
        }
    }

    private func lancer(_ geste: String) {
        info = nil
        erreur = nil
        Task { @MainActor in
            do {
                info = try await modele.cles.executer("\(geste):\(filId)") { k -> String in
                    switch geste {
                    case "relance":
                        try await modele.client!.relancerFil(filId, cle: k)
                        return "La relance est envoyée."
                    case "regle":
                        try await modele.client!.direFilRegle(filId, cle: k)
                        return "Merci, la conversation est fermée."
                    default:
                        try await modele.client!.cloreFil(filId, cle: k)
                        return "La conversation est close."
                    }
                }
                version += 1
                apres()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Sous le message d'une autre personne : le signaler.
struct SignalerMessageMobile: View {
    let modele: AppModele
    let filId: String
    let messageId: String
    let apres: () -> Void
    @State private var ouvert = false
    @State private var info: String?
    @State private var erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Button("Signaler ce message", role: .destructive) { ouvert = true }
                .buttonStyle(.borderless)
            if let i = info { Text(i).accessibilityAddTraits(.updatesFrequently) }
            if let e = erreur { MessageErreur(texte: e) }
        }
        .confirmationDialog("Signaler ce message", isPresented: $ouvert, titleVisibility: .visible) {
            ForEach(MessagerieGestes.motifs, id: \.code) { m in
                Button(m.libelle) { envoyer(m.code) }
            }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text(MessagerieGestes.danger)
        }
    }

    private func envoyer(_ motif: String) {
        info = nil
        erreur = nil
        Task { @MainActor in
            do {
                info = try await modele.cles.executer("signaler:\(messageId):\(motif)") { k in
                    MessagerieGestes.annonceSignalement(try await modele.client!.signalerMessage(filId, messageId: messageId, motif: motif, cle: k))
                }
                apres()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Sous un message que l'on a écrit : corriger ou retirer (délais jugés par le serveur).
struct GestesMessageMobile: View {
    let modele: AppModele
    let messageId: String
    let corps: String
    let apres: () -> Void
    @State private var corriger = false
    @State private var retirer = false
    @State private var texte = ""
    @State private var erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Button("Corriger") { texte = corps; corriger = true }
                Button("Retirer") { retirer = true }
            }
            .buttonStyle(.borderless)
            if let e = erreur { MessageErreur(texte: e) }
        }
        .alert("Corriger le message", isPresented: $corriger) {
            TextField("Votre message", text: $texte)
            Button("Enregistrer") {
                let nouveau = String(texte.prefix(5000)).trimmingCharacters(in: .whitespacesAndNewlines)
                guard !nouveau.isEmpty else { return }
                lancer("corriger:\(messageId):\(nouveau)") { k in try await modele.client!.corrigerMessage(messageId, corps: nouveau, cle: k) }
            }
            Button("Annuler", role: .cancel) {}
        }
        .confirmationDialog("Retirer ce message ?", isPresented: $retirer, titleVisibility: .visible) {
            Button("Retirer", role: .destructive) {
                lancer("retirer:\(messageId)") { k in try await modele.client!.retirerMessage(messageId, cle: k) }
            }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Il ne sera plus lisible par les destinataires ; l'établissement en garde la trace.")
        }
    }

    private func lancer(_ intention: String, _ appel: @escaping (String) async throws -> Void) {
        erreur = nil
        Task { @MainActor in
            do {
                try await modele.cles.executer(intention) { k in try await appel(k) }
                apres()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Mots du carnet qui attendent la signature de la famille (ou de l'élève majeur).
struct EcranMotsASigner: View {
    let modele: AppModele
    let profil: Profil
    let eleveId: String?
    @State private var aSigner: MotCarnet?
    @State private var confirmer = false
    @State private var version = 0
    @State private var info: String?
    @State private var erreur: String?

    var body: some View {
        List {
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if profil == .famille {
                NavigationLink("Écrire un mot à l'établissement") { EcranMotFamille(modele: modele) }
            }
            Chargeur(modele: modele, cle: "mots#\(version)", charger: { direct(try await charger()) }) { mots, _ in
                if mots.isEmpty { Text("Rien à signer.") }
                ForEach(mots) { m in
                    VStack(alignment: .leading, spacing: 6) {
                        Text("\(MessagerieGestes.libelleType(m.typeMot)) · \(dateFr(m.creeLe))").font(Academie.police(.caption))
                        Text(m.corps)
                        Button("Signer") { aSigner = m; confirmer = true }.buttonStyle(.borderedProminent)
                    }
                }
            }
        }
        .navigationTitle("Mots à signer")
        .masqueSiCapture()
        .confirmationDialog("Signer ce mot ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Signer") { if let m = aSigner { Task { await signer(m) } } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Votre signature atteste que vous l'avez lu. Elle ne s'annule pas.")
        }
    }

    private func charger() async throws -> [MotCarnet] {
        let ids: [String]
        if profil == .famille {
            ids = try await modele.client!.enfantsMessagerie().map(\.id)
        } else {
            ids = eleveId.map { [$0] } ?? []
        }
        var tous: [MotCarnet] = []
        for id in ids { tous += try await modele.client!.carnetEleve(id) }
        return MessagerieGestes.aSigner(tous)
    }

    @MainActor
    private func signer(_ m: MotCarnet) async {
        erreur = nil
        info = nil
        do {
            try await modele.cles.executer("signer:\(m.messageId)") { k in try await modele.client!.signerMot(m.messageId, cle: k) }
            info = "Mot signé."
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
            version += 1
        }
    }
}
#endif
