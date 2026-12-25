#if os(iOS)
import AVFoundation
import SwiftUI
import UIKit

/// Lecteur de QR code (AVFoundation, aucune dépendance externe).
struct ScannerQR: UIViewControllerRepresentable {
    var consigne = "Caméra : visez le QR code ScolIA"
    /// Formats lus : QR code par défaut ; le comptoir du CDI ajoute les codes-barres de ses cartes et exemplaires.
    var formats: [AVMetadataObject.ObjectType] = [.qr]
    let surCode: (String) -> Void

    func makeUIViewController(context: Context) -> ControleurScan {
        let c = ControleurScan()
        c.surCode = surCode
        c.consigne = consigne
        c.formats = formats
        return c
    }

    func updateUIViewController(_ uiViewController: ControleurScan, context: Context) {}
}

final class ControleurScan: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    var surCode: ((String) -> Void)?
    var consigne = "Caméra : visez le QR code ScolIA"
    var formats: [AVMetadataObject.ObjectType] = [.qr]
    private let session = AVCaptureSession()
    private var lu = false
    private var apercu: AVCaptureVideoPreviewLayer?

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        view.accessibilityLabel = consigne
        AVCaptureDevice.requestAccess(for: .video) { [weak self] accorde in
            DispatchQueue.main.async { accorde ? self?.configurer() : self?.afficher("Accès à la caméra refusé. Autorisez-le dans Réglages, ou saisissez le texte à la main.") }
        }
    }

    private func afficher(_ message: String) {
        let l = UILabel()
        l.text = message
        l.textColor = .white
        l.numberOfLines = 0
        l.textAlignment = .center
        l.frame = view.bounds.insetBy(dx: 24, dy: 24)
        l.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(l)
        UIAccessibility.post(notification: .announcement, argument: message)
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        apercu?.frame = view.layer.bounds
    }

    private func configurer() {
        guard let camera = AVCaptureDevice.default(for: .video),
              let entree = try? AVCaptureDeviceInput(device: camera),
              session.canAddInput(entree) else { return afficher("Caméra indisponible sur cet appareil.") }
        session.addInput(entree)
        let sortie = AVCaptureMetadataOutput()
        guard session.canAddOutput(sortie) else { return }
        session.addOutput(sortie)
        sortie.setMetadataObjectsDelegate(self, queue: .main)
        sortie.metadataObjectTypes = formats.filter { sortie.availableMetadataObjectTypes.contains($0) }
        let couche = AVCaptureVideoPreviewLayer(session: session)
        couche.frame = view.layer.bounds
        couche.videoGravity = .resizeAspectFill
        view.layer.addSublayer(couche)
        apercu = couche
        DispatchQueue.global(qos: .userInitiated).async { [session] in session.startRunning() }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        session.stopRunning()
    }

    func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput objets: [AVMetadataObject], from connection: AVCaptureConnection) {
        guard !lu, let o = objets.first as? AVMetadataMachineReadableCodeObject, let texte = o.stringValue else { return }
        lu = true
        session.stopRunning()
        surCode?(texte)
    }
}
#endif
