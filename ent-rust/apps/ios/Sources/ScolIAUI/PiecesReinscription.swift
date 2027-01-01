#if os(iOS)
import PhotosUI
import ScolIACore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// Pièces d'une réinscription, miroir de `PiecesReinscription.kt` : la famille photographie chaque page (ou choisit une
/// image, ou un PDF) puis envoie. Les photos sont réduites et réencodées sur l'appareil, sans métadonnées.
struct PiecesDeReinscription: View {
    let modele: AppModele
    let dossierId: String
    @State private var version = 0

    var body: some View {
        Chargeur(modele: modele, cle: "reinscription-pieces:\(dossierId):\(version)", charger: {
            Lecture(valeur: try await modele.client!.piecesReinscription(dossierId), horsLigne: false, horodatage: Date())
        }) { pieces, _ in
            ForEach(pieces, id: \.code) { p in
                LignePiece(modele: modele, dossierId: dossierId, piece: p, deposer: { code, corps, cle in
                    _ = try await modele.client!.deposerPieceReinscription(dossierId, code: code, corps, cle: cle)
                }) { version += 1 }
            }
        }
    }
}

struct LignePiece: View {
    let modele: AppModele
    let dossierId: String
    let piece: PieceADeposer
    let deposer: (String, DepotFichiers, String) async throws -> Void
    let envoyee: () -> Void
    @State private var pages: [Data] = []
    @State private var choix: PhotosPickerItem?
    @State private var appareil = false
    @State private var fichier = false
    @State private var envoi = false
    @State private var message: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(piece.libelle)
            Text(Reinscription.etatPiece(piece)).font(Academie.police(.footnote))
            if let c = piece.consigne, !c.isEmpty { Text(c).font(Academie.police(.footnote)) }
            if Reinscription.aDeposer(piece) {
                if UIImagePickerController.isSourceTypeAvailable(.camera) {
                    Button(pages.isEmpty ? "Photographier" : "Ajouter une page") { appareil = true }
                        .disabled(envoi || pages.count >= Reinscription.pagesMax)
                        .accessibilityIdentifier("piece-photo-\(piece.code)")
                }
                PhotosPicker(pages.isEmpty ? "Choisir une image" : "Ajouter une image", selection: $choix, matching: .images)
                    .disabled(envoi || pages.count >= Reinscription.pagesMax)
                if pages.isEmpty {
                    Button("Choisir un PDF") { fichier = true }.disabled(envoi)
                } else {
                    Text(pages.count == 1 ? "1 page prête" : "\(pages.count) pages prêtes")
                    Button(envoi ? "Envoi…" : "Envoyer") { Task { await envoyer(pages) } }
                        .disabled(envoi)
                        .accessibilityIdentifier("piece-envoyer-\(piece.code)")
                    Button("Recommencer") { pages = []; message = nil }.disabled(envoi)
                }
            }
            if let message { Text(message).font(Academie.police(.footnote)).accessibilityIdentifier("piece-message-\(piece.code)") }
        }
        .buttonStyle(.borderless)
        .fullScreenCover(isPresented: $appareil) {
            AppareilPhotoJointe { image in
                appareil = false
                if let image { ajouter(image) }
            }
            .ignoresSafeArea()
        }
        .onChange(of: choix) { _, item in
            guard let item else { return }
            Task {
                if let d = try? await item.loadTransferable(type: Data.self), let image = UIImage(data: d) {
                    ajouter(image)
                } else {
                    message = "Image illisible."
                }
                choix = nil
            }
        }
        .fileImporter(isPresented: $fichier, allowedContentTypes: [.pdf]) { r in
            guard case .success(let url) = r else { return }
            let acces = url.startAccessingSecurityScopedResource()
            defer { if acces { url.stopAccessingSecurityScopedResource() } }
            guard let d = try? Data(contentsOf: url) else { message = "Fichier illisible."; return }
            Task { await envoyer([d]) }
        }
    }

    private func ajouter(_ image: UIImage) {
        guard let d = preparerImage(image) else { message = "Image illisible."; return }
        pages.append(d)
        message = nil
    }

    @MainActor
    private func envoyer(_ liste: [Data]) async {
        guard let corps = Reinscription.corpsDepot(liste) else {
            message = Reinscription.erreurPages(liste)
            return
        }
        envoi = true
        defer { envoi = false }
        do {
            let intention = "reinscription-piece:\(dossierId):\(piece.code):\(liste.reduce(0, { $0 + $1.count })):\(liste.last?.hashValue ?? 0)"
            try await modele.cles.executer(intention) { k in try await deposer(piece.code, corps, k) }
            pages = []
            message = "Pièce envoyée. L'établissement va la vérifier."
            envoyee()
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
