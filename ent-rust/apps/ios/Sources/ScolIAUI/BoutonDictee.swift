#if os(iOS)
import AVFoundation
import ScolIACore
import Speech
import SwiftUI

/// Bouton « Dicter » ; absent quand l'appareil ne sait pas reconnaître la voix **hors ligne** (aucun repli en ligne).
struct BoutonDictee: View {
    @Binding var saisie: String
    let max: Int
    @StateObject private var moteur = MoteurDictee()

    var body: some View {
        if moteur.disponible {
            Button(moteur.ecoute ? Dictee.arreter : Dictee.bouton) {
                if moteur.ecoute {
                    moteur.arreter()
                } else {
                    let base = saisie
                    moteur.demarrer { texte in saisie = Dictee.ajouter(base, texte, max: max) }
                }
            }
            .frame(minHeight: 44)
            .accessibilityIdentifier("ia-dicter")
            .onDisappear { moteur.arreter() }
            if let m = moteur.message { Text(m).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
    }
}

final class MoteurDictee: ObservableObject {
    @Published var ecoute = false
    @Published var message: String?

    private let reconnaissance = SFSpeechRecognizer(locale: Locale(identifier: "fr-FR"))
    private let audio = AVAudioEngine()
    private var requete: SFSpeechAudioBufferRecognitionRequest?
    private var tache: SFSpeechRecognitionTask?

    var disponible: Bool { reconnaissance?.supportsOnDeviceRecognition == true }

    func demarrer(_ surTexte: @escaping (String) -> Void) {
        message = nil
        SFSpeechRecognizer.requestAuthorization { statut in
            AVAudioApplication.requestRecordPermission { micro in
                DispatchQueue.main.async {
                    guard statut == .authorized, micro else {
                        self.message = Dictee.refus
                        return
                    }
                    self.ecouter(surTexte)
                }
            }
        }
    }

    private func ecouter(_ surTexte: @escaping (String) -> Void) {
        arreter()
        guard let reconnaissance, reconnaissance.supportsOnDeviceRecognition else { return }
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.record, mode: .measurement, options: .duckOthers)
            try session.setActive(true, options: .notifyOthersOnDeactivation)
            let r = SFSpeechAudioBufferRecognitionRequest()
            r.requiresOnDeviceRecognition = true
            r.shouldReportPartialResults = true
            let entree = audio.inputNode
            entree.installTap(onBus: 0, bufferSize: 1024, format: entree.outputFormat(forBus: 0)) { tampon, _ in
                r.append(tampon)
            }
            requete = r
            audio.prepare()
            try audio.start()
            ecoute = true
            tache = reconnaissance.recognitionTask(with: r) { resultat, erreur in
                DispatchQueue.main.async {
                    // Après `arreter()`, un résultat tardif n'écrase plus ce que la personne tape.
                    guard self.requete === r else { return }
                    if let resultat { surTexte(resultat.bestTranscription.formattedString) }
                    if erreur != nil || resultat?.isFinal == true { self.arreter() }
                }
            }
        } catch {
            arreter()
            message = error.localizedDescription
        }
    }

    func arreter() {
        guard requete != nil else { return }
        audio.stop()
        audio.inputNode.removeTap(onBus: 0)
        requete?.endAudio()
        tache?.cancel()
        requete = nil
        tache = nil
        ecoute = false
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}
#endif
