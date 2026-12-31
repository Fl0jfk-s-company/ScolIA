#if os(iOS)
import PDFKit
import ScolIACore
import SwiftUI

/// Coffre de documents de la famille (socle 7), miroir de `Documents.kt` : la liste des documents reçus, puis l'affichage
/// du PDF **dans l'appli** (en mémoire, aucun partage ni copie durable). L'ouverture pose l'accusé de première ouverture :
/// elle ne se fait que sur un geste explicite. Rien en cache hors ligne.
struct EcranDocuments: View {
    let modele: AppModele
    @State private var version = 0

    var body: some View {
        List {
            SectionASigner(modele: modele, parapheur: false)
            SectionPiecesDossier(modele: modele)
            Chargeur(modele: modele, cle: "coffre#\(version)", charger: {
                let enfants = (try? await modele.client!.mesEnfants()) ?? []
                return Lecture(valeur: (CoffreDocuments.ordonner(try await modele.client!.coffre()), enfants), horsLigne: false, horodatage: Date())
            }) { (res: ([LigneCoffre], [EnfantFamille]), _) in
                let n = CoffreDocuments.aOuvrir(res.0)
                if n > 0 { Text("\(n) document\(n > 1 ? "s" : "") à ouvrir.").foregroundStyle(.red) }
                if res.0.isEmpty { Text("Aucun document pour le moment.") }
                ForEach(res.0) { d in
                    NavigationLink { VisionneuseDocument(modele: modele, doc: d) { version += 1 } } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(CoffreDocuments.titre(d)).font(Academie.police(.headline))
                            Text([CoffreDocuments.enfant(d, res.1), CoffreDocuments.detail(d)].compactMap { $0 }.joined(separator: " · "))
                                .font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
                if !res.0.isEmpty { Section { Text(CoffreDocuments.mentionOuverture).font(Academie.police(.footnote)).foregroundStyle(.secondary) } }
            }
        }
        .navigationTitle("Documents")
        .masqueSiCapture()
    }
}

struct VueSurPdf: UIViewRepresentable {
    let document: PDFDocument
    func makeUIView(context: Context) -> PDFView {
        let v = PDFView()
        v.autoScales = true
        v.displayMode = .singlePageContinuous
        v.document = document
        return v
    }
    func updateUIView(_ v: PDFView, context: Context) {}
}

private struct VisionneuseDocument: View {
    let modele: AppModele
    let doc: LigneCoffre
    let fini: () -> Void
    @State private var pdf: PDFDocument?
    @State private var erreur: String?

    var body: some View {
        Group {
            if let p = pdf {
                VueSurPdf(document: p)
            } else if let e = erreur {
                Form { MessageErreur(texte: e) }
            } else {
                ProgressView("Ouverture du document…")
            }
        }
        .navigationTitle(CoffreDocuments.titre(doc))
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .task { await charger() }
        .onDisappear { fini() }
    }

    @MainActor
    private func charger() async {
        do {
            let d = try await modele.client!.ouvrirDocument(doc.miseADispositionId)
            if CoffreDocuments.estPdf(d), let p = PDFDocument(data: d) { pdf = p } else { erreur = CoffreDocuments.messageIllisible }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = "Connexion impossible : le document n'a pas pu être ouvert."
        } catch ErreurApi.introuvable {
            erreur = "Ce document n'est plus disponible."
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Écran du module (registre).
let ecranDocuments = EcranDeclare(.documents) { EcranDocuments(modele: $0.modele) }
#endif
