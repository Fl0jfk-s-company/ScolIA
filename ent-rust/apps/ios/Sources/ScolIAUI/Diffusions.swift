#if os(iOS)
import ScolIACore
import SwiftUI

/// « Messages de l'établissement » (socle 8, N9), dans « Mes notifications », pour tous les rôles, miroir de `Diffusions.kt` : les messages
/// diffusés par la direction, la vie scolaire ou un responsable. Le geste « Marquer comme lu » est explicite (la relance des non-lecteurs
/// s'appuie dessus).
struct SectionDiffusionsRecues: View {
    let modele: AppModele
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        Chargeur(modele: modele, cle: "diffusions-recues", charger: {
            Lecture(valeur: Diffusions.trier(try await modele.client!.diffusionsRecues()), horsLigne: false, horodatage: Date())
        }) { l, recharger in
            if !l.isEmpty {
                Section(Diffusions.titreSection(l)) {
                    if let e = erreur { MessageErreur(texte: e) }
                    ForEach(l.prefix(20)) { d in
                        VStack(alignment: .leading, spacing: 6) {
                            Text(d.titre).font(Academie.police(.headline))
                            Text(d.texte)
                            if d.luLe == nil {
                                Button("Marquer comme lu") { Task { await lire(d, recharger) } }
                                    .buttonStyle(.borderless).disabled(envoi)
                                    .frame(minHeight: 44)
                                    .accessibilityIdentifier("diffusion-lire-\(d.diffusionId)")
                            } else {
                                Text("Lu").font(Academie.police(.footnote))
                            }
                        }
                    }
                }
            }
        }
    }

    @MainActor
    private func lire(_ d: DiffusionRecue, _ recharger: () -> Void) async {
        envoi = true
        defer { envoi = false }
        erreur = await gesteUrgence(modele, succes: nil) {
            try await modele.cles.executer(Diffusions.intentionLire(d.diffusionId)) { (k: String) async throws -> Void in try await modele.client!.lireDiffusion(d.diffusionId, cle: k) }
        }
        recharger()
    }
}
#endif
