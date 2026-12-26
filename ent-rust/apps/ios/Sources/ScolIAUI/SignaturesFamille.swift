#if os(iOS)
import ScolIACore
import SwiftUI

// Signatures de la famille (ou de l'élève majeur), miroir de `SignaturesFamille.kt` (Android) : PAI et carnet de correspondance.
// Le serveur juge tout ; l'écran montre ce que la signature engage et demande confirmation. Rien en cache hors ligne.

/// Bouton « Signer cette version » sous la version à signer d'un PAI ; rien si la personne n'a rien à signer.
struct SignerPai: View {
    let modele: AppModele
    let pai: PaiDeLEleve
    let version: VersionDuPai
    let recharger: () -> Void
    @State private var ouvert = false
    @State private var envoi = false
    @State private var signe = false
    @State private var erreur: String?

    var body: some View {
        if let partie = SignaturesFamille.partieASigner(pai, version) {
            if signe { Text(SignaturesFamille.signePai) }
            if let e = erreur { MessageErreur(texte: e) }
            Button("Signer cette version") { erreur = nil; ouvert = true }
                .disabled(envoi || signe)
                .confirmationDialog("Signer la version \(version.version) du PAI ?", isPresented: $ouvert, titleVisibility: .visible) {
                    Button("Signer") { Task { await signer(partie) } }
                } message: {
                    Text((SignaturesFamille.resume(version) + [SignaturesFamille.mentionPai]).joined(separator: "\n"))
                }
        }
    }

    @MainActor
    private func signer(_ partie: String) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(SignaturesFamille.intentionPai(pai, version, partie), famille: SignaturesFamille.famillePai(pai)) { (k: String) async throws -> PaiSigne in
                try await modele.client!.signerPai(pai, version: version, partie: partie, cle: k)
            }
            signe = true
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Bouton « Signer » d'une ligne du carnet de correspondance.
struct SignerCarnet: View {
    let modele: AppModele
    let entreeId: String
    let titre: String
    let recharger: () -> Void
    @State private var ouvert = false
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        if let e = erreur { MessageErreur(texte: e) }
        Button("Signer") { erreur = nil; ouvert = true }
            .disabled(envoi)
            .confirmationDialog("Signer le carnet ?", isPresented: $ouvert, titleVisibility: .visible) {
                Button("Signer") { Task { await signer() } }
            } message: {
                Text("\(titre)\nVotre signature indique que vous avez pris connaissance de ce mot.")
            }
    }

    @MainActor
    private func signer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(SignaturesFamille.intentionCarnet(entreeId)) { (k: String) async throws -> CarnetSigne in
                try await modele.client!.signerCarnet(entreeId, cle: k)
            }
            recharger()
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
