#if os(iOS)
import PDFKit
import SwiftUI
import ScolIACore

/// Mes conventions de stage (élève, responsables), miroir de `ConventionsStage.kt` : où en est chaque signature, se faire
/// renvoyer son lien personnel et lire la convention en PDF dans l'appli.
struct EcranConventionsStage: View {
    let modele: AppModele
    let estEleve: Bool

    var body: some View {
        Chargeur(modele: modele, cle: "conventions-stage", charger: {
            Lecture(valeur: try await modele.client!.mesConventionsStage(), horsLigne: false, horodatage: Date())
        }) { liste, _ in
            List {
                if liste.isEmpty { Text("Aucune convention de stage.") }
                ForEach(liste) { CarteConvention(modele: modele, c: $0, estEleve: estEleve) }
            }
        }
        .navigationTitle("Conventions de stage")
    }
}

private struct CarteConvention: View {
    let modele: AppModele
    let c: MaConvention
    let estEleve: Bool
    @State private var message: String?
    @State private var erreur: String?
    @State private var enCours = false

    var body: some View {
        Section {
            Ligne(titre: c.eleve, detail: ConventionsStage.detail(c))
            NavigationLink("Lire la convention") { PdfConvention(modele: modele, id: c.stageId) }
            if c.aSigner {
                Button("Recevoir mon lien de signature") { Task { await recevoir() } }
                    .disabled(enCours)
            }
            if let m = message { Text(m) }
            if let e = erreur { MessageErreur(texte: e) }
            if c.etat == "signee" {
                NavigationLink("J'ai un problème") { AlerteStage(modele: modele, stageId: c.stageId, estEleve: estEleve) }
            }
        }
    }

    @MainActor
    private func recevoir() async {
        enCours = true
        erreur = nil
        do {
            message = ConventionsStage.compteRendu(try await modele.client!.monLienConvention(c.stageId))
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
        enCours = false
    }
}

/// « J'ai un problème » : le référent est prévenu tout de suite. Rien n'est gardé sur l'appareil.
private struct AlerteStage: View {
    let modele: AppModele
    let stageId: String
    let estEleve: Bool
    @State private var type = "aide"
    @State private var motif = ""
    @State private var message: String?
    @State private var erreur: String?
    @State private var enCours = false

    var body: some View {
        Form {
            Text(ConventionsStage.urgence)
            Picker("De quoi s'agit-il ?", selection: $type) {
                ForEach(ConventionsStage.motifsAlerte(estEleve: estEleve), id: \.0) { Text($0.1).tag($0.0) }
            }
            TextField("Ce qui se passe", text: $motif, axis: .vertical)
            Button("Envoyer") { Task { await envoyer() } }
                .disabled(enCours || motif.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            if let m = message { Text(m) }
            if let e = erreur { MessageErreur(texte: e) }
        }
        .navigationTitle("J'ai un problème")
    }

    @MainActor
    private func envoyer() async {
        enCours = true
        erreur = nil
        do {
            try await modele.client!.alerterStage(stageId, type: type, motif: motif)
            message = "Votre message est parti."
            motif = ""
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
        enCours = false
    }
}

/// La convention en PDF, en mémoire : aucun partage ni copie durable.
private struct PdfConvention: View {
    let modele: AppModele
    let id: String
    @State private var pdf: PDFDocument?
    @State private var erreur: String?

    var body: some View {
        Group {
            if let p = pdf {
                VueSurPdf(document: p)
            } else if let e = erreur {
                Form { MessageErreur(texte: e) }
            } else {
                ProgressView("Ouverture de la convention…")
            }
        }
        .navigationTitle("Convention")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .task { await charger() }
    }

    @MainActor
    private func charger() async {
        do {
            let d = try await modele.client!.conventionStagePdf(id)
            if CoffreDocuments.estPdf(d), let p = PDFDocument(data: d) { pdf = p } else { erreur = "La convention ne peut pas être affichée." }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Écran du module (registre).
let ecranConventionsStage = EcranDeclare(.conventionsStage) { EcranConventionsStage(modele: $0.modele, estEleve: $0.espace.profil == .eleve) }
#endif
