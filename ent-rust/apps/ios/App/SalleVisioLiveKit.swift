import LiveKit
import ScolIAUI
import SwiftUI

/// Salle de visioconférence d'un rendez-vous, par le SDK LiveKit natif (Apache-2.0). L'adresse (`wss://`) et le jeton court
/// viennent du serveur ENT, qui a jugé l'entrée ; ils ne sont ni affichés, ni journalisés, ni conservés.
struct SalleVisioLiveKit: SalleVisioFournisseur {
    @MainActor func vue(url: String, jeton: String, quitter: @escaping () -> Void) -> AnyView {
        AnyView(SalleVisioVue(url: url, jeton: jeton, quitter: quitter))
    }
}

private struct SalleVisioVue: View {
    let url: String
    let jeton: String
    let quitter: () -> Void

    @StateObject private var salle = Room()
    @State private var micro = true
    @State private var camera = true
    @State private var erreur: String?

    var body: some View {
        VStack(spacing: 12) {
            if let e = erreur { Text(e).foregroundStyle(.red) }
            ZStack {
                Color.black
                if let piste = distante {
                    SwiftUIVideoView(piste)
                } else {
                    Text("En attente de votre interlocuteur…").foregroundStyle(.white)
                }
            }
            .frame(maxHeight: .infinity)
            HStack {
                Button(micro ? "Couper le micro" : "Activer le micro") {
                    micro.toggle()
                    Task { try? await salle.localParticipant.setMicrophone(enabled: micro) }
                }
                Button(camera ? "Couper la caméra" : "Activer la caméra") {
                    camera.toggle()
                    Task { try? await salle.localParticipant.setCamera(enabled: camera) }
                }
                Button("Quitter la salle", role: .destructive) { Task { await sortir() } }
            }
            .buttonStyle(.bordered)
        }
        .padding()
        .task { await entrer() }
        // L'écran ne se met pas en veille pendant la conversation.
        .onAppear { UIApplication.shared.isIdleTimerDisabled = true }
        .onDisappear {
            UIApplication.shared.isIdleTimerDisabled = false
            Task { await salle.disconnect() }
        }
    }

    private var distante: VideoTrack? {
        for p in salle.remoteParticipants.values {
            if let t = p.videoTracks.first?.track as? VideoTrack { return t }
        }
        return nil
    }

    private func entrer() async {
        do {
            try await salle.connect(url: url, token: jeton)
        } catch {
            erreur = "Connexion à la visioconférence impossible."
            return
        }
        // Micro et caméra se règlent chacun à part : un refus de l'un n'empêche ni la connexion ni l'autre.
        do { try await salle.localParticipant.setMicrophone(enabled: true) } catch {
            micro = false
            erreur = "Le micro n'est pas autorisé ou n'a pas pu être activé : vous êtes connecté en écoute."
        }
        do { try await salle.localParticipant.setCamera(enabled: true) } catch {
            camera = false
            erreur = (erreur == nil ? "" : erreur! + " ") + "La caméra n'est pas autorisée ou n'a pas pu être activée."
        }
    }

    private func sortir() async {
        await salle.disconnect()
        quitter()
    }
}
