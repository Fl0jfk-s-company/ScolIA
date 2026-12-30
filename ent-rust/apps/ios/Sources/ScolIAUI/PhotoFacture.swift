#if os(iOS)
import PhotosUI
import ScolIACore
import SwiftUI
import UIKit

let ecranPhotoFacture = EcranDeclare(.photoFacture) { EcranPhotoFacture(modele: $0.modele) }

/// Redresse, réduit et réencode en JPEG (le dessin applique l'orientation et ne recopie aucune métadonnée).
func preparerImagePartagee(_ image: UIImage) -> Data? {
    let cote = max(image.size.width, image.size.height) * image.scale
    guard cote > 0 else { return nil }
    let echelle = min(1, CGFloat(PhotoFacture.coteMax) / cote)
    let taille = CGSize(width: image.size.width * image.scale * echelle, height: image.size.height * image.scale * echelle)
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    return UIGraphicsImageRenderer(size: taille, format: format).jpegData(withCompressionQuality: 0.85) { _ in
        image.draw(in: CGRect(origin: .zero, size: taille))
    }
}

struct AppareilPhotoPartage: UIViewControllerRepresentable {
    let termine: (UIImage?) -> Void

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let c = UIImagePickerController()
        c.sourceType = .camera
        c.delegate = context.coordinator
        return c
    }

    func updateUIViewController(_ c: UIImagePickerController, context: Context) {}

    func makeCoordinator() -> Coordinateur { Coordinateur(termine: termine) }

    final class Coordinateur: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let termine: (UIImage?) -> Void
        init(termine: @escaping (UIImage?) -> Void) { self.termine = termine }

        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            termine(info[.originalImage] as? UIImage)
        }

        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) { termine(nil) }
    }
}

/// Photo de facture (socle 48, CG-M1, lot CG20), miroir de `PhotoFacture.kt` : prendre ou choisir une image et la déposer.
/// Le serveur décide de tout ; la lecture et la validation restent sur le web. Rien n'est écrit sur le disque par cet écran.
struct EcranPhotoFacture: View {
    let modele: AppModele
    @State private var type = "facture"
    @State private var choix: PhotosPickerItem?
    @State private var appareil = false
    @State private var photo: DeposerPieceMobileBody?
    @State private var envoi = false
    @State private var message: String?

    var body: some View {
        Form {
            Section("Déposer une pièce comptable") {
                Picker("Type", selection: $type) {
                    ForEach(PhotoFacture.types, id: \.code) { t in Text(t.libelle).tag(t.code) }
                }
                if UIImagePickerController.isSourceTypeAvailable(.camera) {
                    Button("Prendre en photo") { appareil = true }
                        .disabled(envoi)
                        .accessibilityIdentifier("facture-photographier")
                }
                PhotosPicker("Choisir une image", selection: $choix, matching: .images)
                    .disabled(envoi)
                    .accessibilityIdentifier("facture-choisir")
            }
            if let p = photo {
                Section {
                    Text("Image prête : \(p.nom)")
                    Button("Envoyer") { Task { await envoyer() } }
                        .disabled(envoi)
                        .accessibilityIdentifier("facture-envoyer")
                }
            }
            if let message { Text(message).font(Academie.police(.footnote)) }
            Text("La lecture et la validation de la facture se font sur le web. Un ticket de note de frais se dépose dans « Notes de frais ».").font(Academie.police(.footnote))
        }
        .navigationTitle("Photo de facture")
        .fullScreenCover(isPresented: $appareil) {
            AppareilPhotoPartage { image in
                appareil = false
                if let image { retenir(image) }
            }
            .ignoresSafeArea()
        }
        .onChange(of: choix) { _, item in
            guard let item else { return }
            Task {
                if let d = try? await item.loadTransferable(type: Data.self), let image = UIImage(data: d) {
                    retenir(image)
                } else {
                    message = "Image illisible."
                }
                choix = nil
            }
        }
        .onChange(of: type) { _, t in photo?.typePiece = t }
    }

    private func retenir(_ image: UIImage) {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "yyyyMMdd-HHmmss"
        photo = preparerImagePartagee(image).flatMap { PhotoFacture.corps(nom: PhotoFacture.nom(f.string(from: Date())), octets: $0, typePiece: type) }
        message = photo == nil ? "Image illisible ou trop lourde." : nil
    }

    private func envoyer() async {
        guard let p = photo else { return }
        envoi = true
        defer { envoi = false }
        do {
            let r = try await modele.cles.executer(PhotoFacture.intention(p)) { k in try await modele.client!.deposerPieceFacture(p, cle: k) }
            photo = nil
            message = PhotoFacture.message(r)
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
