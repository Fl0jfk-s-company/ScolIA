#if os(iOS)
import PDFKit
import SwiftUI
import ScolIACore

/// Mes conventions de stage (élève, responsables), miroir de `ConventionsStage.kt` : où en est chaque signature, se faire
/// renvoyer son lien personnel et lire la convention en PDF dans l'appli.
struct EcranConventionsStage: View {
    let modele: AppModele

    var body: some View {
        Chargeur(modele: modele, cle: "conventions-stage", charger: {
            Lecture(valeur: try await modele.client!.mesConventionsStage(), horsLigne: false, horodatage: Date())
        }) { liste, _ in
            List {
                if liste.isEmpty { Text("Aucune convention de stage.") }
                ForEach(liste) { CarteConvention(modele: modele, c: $0) }
            }
        }
        .navigationTitle("Conventions de stage")
    }
}

private struct CarteConvention: View {
    let modele: AppModele
    let c: MaConvention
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
let ecranConventionsStage = EcranDeclare(.conventionsStage) { EcranConventionsStage(modele: $0.modele) }
#endif
