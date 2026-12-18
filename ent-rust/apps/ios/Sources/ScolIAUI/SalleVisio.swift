#if os(iOS)
import SwiftUI

/// Entrée en salle : adresse du serveur média et jeton court. Jamais journalisé ni conservé (`description` masquée).
struct EntreeSalle: Identifiable, CustomStringConvertible {
    let id = UUID()
    let url: String
    let jeton: String
    var description: String { "EntreeSalle(url: \(url), jeton: ***)" }
}

/// Le média de la visio passe par le SDK LiveKit natif (Apache-2.0), qui est branché dans l'appli (`App/`) : ces
/// bibliothèques restent sans dépendance native et testables sous Linux. L'appli enregistre son fournisseur au démarrage.
public protocol SalleVisioFournisseur {
    @MainActor func vue(url: String, jeton: String, quitter: @escaping () -> Void) -> AnyView
}

public enum SalleVisioConfig {
    /// Renseigné par l'appli (`ScolIAApp`). Sans fournisseur, la salle affiche un message au lieu de planter.
    @MainActor public static var fournisseur: SalleVisioFournisseur?
}

struct SalleVisioHote: View {
    let url: String
    let jeton: String
    let quitter: () -> Void

    var body: some View {
        if let f = SalleVisioConfig.fournisseur {
            f.vue(url: url, jeton: jeton, quitter: quitter)
        } else {
            VStack(spacing: 16) {
                Text("La visioconférence n'est pas disponible dans cette version de l'appli.")
                Button("Fermer", action: quitter).buttonStyle(.borderedProminent)
            }.padding()
        }
    }
}
#endif
