#if os(iOS)
import PhotosUI
import ScolIACore
import SwiftUI
import UIKit

/// Pièces demandées à la famille (socle 7, lot D5), miroir de `PiecesDossier.kt`. Sans demande, la section n'apparaît pas.
struct SectionPiecesDossier: View {
    let modele: AppModele
    @State private var sujets: [PiecesDossierSujet] = []
    @State private var version = 0

    var body: some View {
        Group {
            ForEach(Array(sujets.enumerated()), id: \.offset) { _, sujet in
                Section(sujet.prenom.isEmpty ? "Pièces demandées" : "Pièces demandées pour \(sujet.prenom)") {
                    ForEach(sujet.lignes) { piece in
                        LignePieceDossier(modele: modele, piece: piece) { version += 1 }
                    }
                }
            }
        }
        .task(id: version) {
            do {
                sujets = try await modele.client!.mesPiecesDossier()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                sujets = []
            }
        }
    }
}

private struct LignePieceDossier: View {
    let modele: AppModele
    let piece: PieceDossier
    let deposee: () -> Void
    @State private var photos: [Data] = []
    @State private var choix: PhotosPickerItem?
    @State private var appareil = false
    @State private var envoi = false
    @State private var message: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(piece.libelle).font(Academie.police(.headline))
            Text([PiecesDossier.etat(piece), PiecesDossier.echeance(piece)].compactMap { $0 }.joined(separator: " · "))
                .font(Academie.police(.subheadline)).foregroundStyle(.secondary)
            if !piece.motif.isEmpty { Text(piece.motif).font(Academie.police(.footnote)) }
            if !piece.conseil.isEmpty { Text(piece.conseil).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
        if PiecesDossier.aDeposer(piece) {
            if UIImagePickerController.isSourceTypeAvailable(.camera) {
                Button("Prendre en photo") { appareil = true }
                    .disabled(envoi)
                    .fullScreenCover(isPresented: $appareil) {
                        AppareilPhotoPartage { image in
                            appareil = false
                            if let image { ajouter(image) }
                        }
                        .ignoresSafeArea()
                    }
            }
            PhotosPicker("Choisir une image", selection: $choix, matching: .images)
                .disabled(envoi)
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
            if !photos.isEmpty {
                Button("Envoyer \(photos.count) page\(photos.count > 1 ? "s" : "")") { Task { await envoyer() } }
                    .disabled(envoi)
                Button("Retirer les photos", role: .destructive) { photos = [] }
                    .disabled(envoi)
            }
        }
        if let message { Text(message).font(Academie.police(.footnote)) }
    }

    private func ajouter(_ image: UIImage) {
        if let d = preparerImagePartagee(image) {
            photos.append(d)
            message = nil
        } else {
            message = "Image illisible."
        }
    }

    private func envoyer() async {
        guard let fichiers = PiecesDossier.corps(photos) else {
            message = "Envoi trop lourd ou trop de pages."
            return
        }
        envoi = true
        defer { envoi = false }
        do {
            try await modele.cles.executer(PiecesDossier.intention(piece.demandeId, fichiers)) { k in
                try await modele.client!.deposerPieceDossier(piece.demandeId, fichiers: fichiers, cle: k)
            }
            photos = []
            message = PiecesDossier.messageDeposee
            deposee()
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
