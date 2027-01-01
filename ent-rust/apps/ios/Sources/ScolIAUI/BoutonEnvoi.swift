#if os(iOS)
import ScolIACore
import SwiftUI

/// Bouton d'un envoi unique, miroir de `BoutonEnvoi.kt` : une intention, une clé d'idempotence, désactivé pendant l'envoi.
/// Après succès, la phrase `fait` remplace le bouton ; un refus du serveur se lit tel quel sous le bouton.
struct BoutonEnvoi: View {
    let modele: AppModele
    let id: String
    let libelle: String
    let intention: String
    let fait: String
    let appel: (String) async throws -> Void
    @State private var envoi = false
    @State private var reussi = false
    @State private var erreur: String?

    var body: some View {
        if reussi {
            Text(fait).accessibilityAddTraits(.updatesFrequently).accessibilityIdentifier("\(id)-fait")
        } else {
            Button(libelle) { Task { await envoyer() } }
                .disabled(envoi)
                .frame(minHeight: 44)
                .accessibilityIdentifier(id)
            if let e = erreur { MessageErreur(texte: e) }
        }
    }

    @MainActor
    private func envoyer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(intention) { (k: String) async throws -> Bool in
                try await appel(k)
                return true
            }
            reussi = true
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
