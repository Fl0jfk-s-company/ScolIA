#if os(iOS)
import ScolIACore
import SwiftUI

/// Déclarations des écrans (une ligne chacune dans `RegistreEcrans`).
let ecranDemarches = EcranDeclare(.demarches) { EcranDemarches(modele: $0.modele) }
let ecranPortesOuvertes = EcranDeclare(.portesOuvertes) { EcranPortesOuvertes(modele: $0.modele) }

private struct Espace {
    let jeton: String
    let dossiers: [ResumeDemarche]
}

/// Mes démarches, miroir de `Demarches.kt` : les demandes d'admission, la décision publiée, la réponse à la place
/// proposée, le contrat à signer et les pièces. Rien n'est gardé hors ligne.
struct EcranDemarches: View {
    let modele: AppModele
    @State private var version = 0
    @State private var ouvert: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "demarches-\(version)", charger: {
                let jeton = try await modele.client!.ouvrirDemarches()
                let espace = try await modele.client!.mesDemarches(jeton)
                return Lecture(valeur: Espace(jeton: jeton, dossiers: Demarches.admissions(espace)), horsLigne: false, horodatage: Date())
            }) { espace, _ in
                if espace.dossiers.isEmpty { Section { Text("Aucune demande d'admission à suivre.") } }
                ForEach(espace.dossiers) { d in
                    Section(Demarches.titre(d)) {
                        Text(Demarches.detail(d))
                        Button(ouvert == d.id ? "Refermer" : "Ouvrir le dossier") { ouvert = ouvert == d.id ? nil : d.id }
                            .accessibilityIdentifier("demarche-ouvrir-\(d.id)")
                        if ouvert == d.id {
                            DetailDossier(modele: modele, jeton: espace.jeton, dossier: d) { version += 1 }
                        }
                    }
                }
            }
        }
    }
}

private struct DetailDossier: View {
    let modele: AppModele
    let jeton: String
    let dossier: ResumeDemarche
    let change: () -> Void
    @State private var version = 0

    var body: some View {
        Chargeur(modele: modele, cle: "demarche:\(dossier.id):\(version)", charger: {
            Lecture(valeur: try await modele.client!.detailDemarche(jeton, id: dossier.id), horsLigne: false, horodatage: Date())
        }) { d, _ in
            if d.decision.publiee {
                Decision(modele: modele, jeton: jeton, dossier: dossier, decision: d.decision) { version += 1; change() }
            }
            if let c = d.contrat {
                Contrat(modele: modele, jeton: jeton, dossier: dossier, contrat: c) { version += 1 }
            }
            if !d.pieces.isEmpty { Text("Pièces demandées").font(Academie.police(.headline)) }
            ForEach(d.pieces, id: \.code) { p in
                LignePiece(modele: modele, dossierId: dossier.id, piece: p, deposer: { code, corps, cle in
                    try await modele.client!.deposerPieceDemarche(jeton, id: dossier.id, code: code, corps, cle: cle)
                }) { version += 1 }
            }
        }
    }
}

private struct Decision: View {
    let modele: AppModele
    let jeton: String
    let dossier: ResumeDemarche
    let decision: DecisionDemarche
    let fait: () -> Void
    @State private var choix: String?
    @State private var envoi = false
    @State private var message: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(Demarches.libelleSens(decision.sens)).font(Academie.police(.headline))
            if let o = decision.offre { Text(o) }
            if let m = decision.motifCommunique, !m.isEmpty { Text(m) }
            if let r = decision.reserve, !r.isEmpty { Text("Sous réserve : \(r)") }
            if let p = decision.positionAttente { Text("Votre position sur la liste d'attente : \(p).") }
            ForEach(decision.conditions ?? [], id: \.libelle) { c in
                Text("\(c.libelle) : \(c.remplie ? "fait" : "à faire")").font(Academie.police(.footnote))
            }
            if Demarches.peutRepondre(decision) {
                if let avant = decision.proposition?.repondreAvant { Text("Réponse attendue avant le \(Reinscription.jour(avant)).") }
                Button("J'accepte la place") { choix = "acceptee" }.disabled(envoi).accessibilityIdentifier("place-accepter")
                Button("Je refuse la place", role: .destructive) { choix = "declinee" }.disabled(envoi).accessibilityIdentifier("place-refuser")
            }
            if let message { Text(message).font(Academie.police(.footnote)) }
        }
        .buttonStyle(.borderless)
        .confirmationDialog(choix == "declinee" ? "Renoncer à la place ?" : "Accepter la place ?",
                            isPresented: Binding(get: { choix != nil }, set: { if !$0 { choix = nil } }),
                            titleVisibility: .visible) {
            Button("Confirmer") {
                guard let reponse = choix else { return }
                envoi = true
                Task { await repondre(reponse) }
            }
            Button("Retour", role: .cancel) {}
        } message: {
            Text(choix == "declinee" ? "La place proposée à \(Demarches.titre(dossier)) sera perdue."
                                     : "L'établissement sera prévenu que \(Demarches.titre(dossier)) vient.")
        }
    }

    @MainActor
    private func repondre(_ reponse: String) async {
        defer { envoi = false }
        do {
            try await modele.cles.executer("demarche-place:\(dossier.id):\(reponse)") { k in
                try await modele.client!.repondrePlace(jeton, id: dossier.id, reponse: reponse, cle: k)
            }
            message = "Réponse enregistrée."
            fait()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let msg) {
            modele.miseAJourRequise = msg
        } catch {
            message = error.localizedDescription
        }
    }
}

private struct Contrat: View {
    let modele: AppModele
    let jeton: String
    let dossier: ResumeDemarche
    let contrat: ContratDemarche
    let signe: () -> Void
    @State private var nom = ""
    @State private var accepte = false
    @State private var envoi = false
    @State private var message: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Contrat de scolarisation").font(Academie.police(.headline))
            DisclosureGroup("Lire le contrat") { Text(contrat.texte).font(Academie.police(.footnote)) }
            if contrat.signeLe != nil {
                Text("Signé par \(contrat.signataireNom ?? "").")
            } else {
                TextField("Votre nom et votre prénom", text: $nom).textFieldStyle(.roundedBorder).accessibilityIdentifier("contrat-nom")
                Toggle("J'ai lu le contrat et je l'accepte", isOn: $accepte).accessibilityIdentifier("contrat-accord")
                Button(envoi ? "Signature…" : "Signer le contrat") {
                    message = Demarches.erreurSignature(nom: nom, accepte: accepte)
                    if message == nil {
                        envoi = true
                        Task { await signer() }
                    }
                }
                .disabled(envoi)
                .accessibilityIdentifier("contrat-signer")
            }
            if let message { Text(message).font(Academie.police(.footnote)) }
        }
        .buttonStyle(.borderless)
    }

    @MainActor
    private func signer() async {
        defer { envoi = false }
        let corps = CorpsSignatureContrat(nom: nom.trimmingCharacters(in: .whitespacesAndNewlines), empreinte: contrat.empreinte, accepte: accepte)
        do {
            try await modele.cles.executer("demarche-contrat:\(dossier.id):\(corps.empreinte):\(corps.nom)") { k in
                try await modele.client!.signerContrat(jeton, id: dossier.id, corps, cle: k)
            }
            message = "Contrat signé."
            signe()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let msg) {
            modele.miseAJourRequise = msg
        } catch {
            message = error.localizedDescription
        }
    }
}

/// Portes ouvertes : l'accueil lit le code présenté par la famille, la visite est notée « venu ».
struct EcranPortesOuvertes: View {
    let modele: AppModele
    @State private var scanner = false
    @State private var message: String?
    @State private var pointes = 0

    var body: some View {
        List {
            Section {
                Button("Lire un code") { scanner = true }.accessibilityIdentifier("po-scanner")
                if let message { Text(message).accessibilityIdentifier("po-message") }
                if pointes > 0 { Text("\(pointes) visiteur(s) noté(s) depuis l'ouverture de cet écran.") }
            }
        }
        .sheet(isPresented: $scanner) {
            ScannerQR(consigne: "Caméra : visez le code du visiteur") { code in
                scanner = false
                guard let visite = AccueilPortesOuvertes.visite(code) else {
                    message = AccueilPortesOuvertes.codeInconnu
                    return
                }
                Task { await pointer(visite) }
            }
            .ignoresSafeArea()
        }
    }

    @MainActor
    private func pointer(_ visite: String) async {
        do {
            try await modele.cles.executer("po-venu:\(visite)") { k in try await modele.client!.pointerVisiteur(visite, cle: k) }
            pointes += 1
            message = "Visiteur noté présent."
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let msg) {
            modele.miseAJourRequise = msg
        } catch {
            message = error.localizedDescription
        }
    }
}
#endif
