#if os(iOS)
import AVFoundation
import ScolIACore
import Speech
import SwiftUI

/// Dictée **sur l'appareil** (socle 30, CH9), miroir de `Dictee.kt` : `requiresOnDeviceRecognition = true`, jamais de service en
/// ligne ; si la langue n'est pas prise en charge localement, le bouton n'apparaît pas. Aucun son n'est conservé ni envoyé.
@MainActor
final class DicteeApple: ObservableObject {
    @Published var ecoute = false
    @Published var message: String?

    private let reconnaisseur = SFSpeechRecognizer(locale: Locale(identifier: "fr-FR"))
    private let moteur = AVAudioEngine()
    private var requete: SFSpeechAudioBufferRecognitionRequest?
    private var tache: SFSpeechRecognitionTask?

    var disponible: Bool { reconnaisseur?.supportsOnDeviceRecognition == true }

    func basculer(auTexte: @escaping (String) -> Void) async {
        if ecoute { arreter(); return }
        message = nil
        guard await autorise() else { message = Dictee.permissionRefusee; return }
        demarrer(auTexte: auTexte)
    }

    private func autorise() async -> Bool {
        let parole = await withCheckedContinuation { (c: CheckedContinuation<Bool, Never>) in
            SFSpeechRecognizer.requestAuthorization { c.resume(returning: $0 == .authorized) }
        }
        guard parole else { return false }
        return await withCheckedContinuation { (c: CheckedContinuation<Bool, Never>) in
            AVAudioSession.sharedInstance().requestRecordPermission { c.resume(returning: $0) }
        }
    }

    private func demarrer(auTexte: @escaping (String) -> Void) {
        guard let reconnaisseur, reconnaisseur.supportsOnDeviceRecognition else { message = Dictee.indisponible; return }
        let r = SFSpeechAudioBufferRecognitionRequest()
        r.requiresOnDeviceRecognition = true
        r.shouldReportPartialResults = false
        requete = r
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.record, mode: .measurement, options: .duckOthers)
            try session.setActive(true, options: .notifyOthersOnDeactivation)
            let entree = moteur.inputNode
            entree.installTap(onBus: 0, bufferSize: 1024, format: entree.outputFormat(forBus: 0)) { tampon, _ in r.append(tampon) }
            moteur.prepare()
            try moteur.start()
        } catch {
            arreter()
            message = Dictee.indisponible
            return
        }
        ecoute = true
        tache = reconnaisseur.recognitionTask(with: r) { [weak self] resultat, erreur in
            Task { @MainActor in
                guard let self else { return }
                if let resultat, resultat.isFinal {
                    let t = resultat.bestTranscription.formattedString
                    self.arreter()
                    auTexte(t)
                } else if erreur != nil {
                    self.arreter()
                }
            }
        }
    }

    func arreter() {
        if moteur.isRunning { moteur.stop() }
        moteur.inputNode.removeTap(onBus: 0)
        requete?.endAudio()
        tache?.cancel()
        requete = nil
        tache = nil
        ecoute = false
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}

/// Bouton « Dicter » : à la fin de l'écoute, `auTexte` reçoit le texte reconnu (à ajouter au champ avec `Dictee.ajouter`).
struct BoutonDictee: View {
    let auTexte: (String) -> Void
    @StateObject private var dictee = DicteeApple()

    var body: some View {
        if dictee.disponible {
            VStack(alignment: .leading) {
                Button(dictee.ecoute ? "Arrêter la dictée" : "Dicter") { Task { await dictee.basculer(auTexte: auTexte) } }
                Text(dictee.ecoute ? Dictee.enCours : Dictee.mention).font(.footnote).foregroundStyle(.secondary)
                if let m = dictee.message { Text(m).font(.footnote).foregroundStyle(.red) }
            }
            .onDisappear { dictee.arreter() }
        }
    }
}
#endif
