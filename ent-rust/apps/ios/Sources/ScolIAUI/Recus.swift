#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranRecus = EcranDeclare(.recus) { EcranRecus(modele: $0.modele) }

/// Reçus et quittances de la famille (socle 25, lot P1d), miroir de `Recus.kt` (écran Android). Lecture seule : le serveur
/// ne renvoie que les pièces des comptes dont la famille est payeuse.
struct EcranRecus: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mes-recus", charger: {
                direct(try await modele.client!.mesRecus())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun reçu ni quittance pour le moment.") }
                ForEach(Recus.ordonnes(liste)) { r in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(Recus.titre(r)).font(Academie.police(.headline))
                        Text(Recus.sousTitre(r)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                        ForEach(r.lignes) { l in
                            Text(Recus.libelleLigne(l)).font(Academie.police(.footnote))
                        }
                        if let a = Recus.alerteConformite(r) {
                            Text(a).font(Academie.police(.footnote)).foregroundStyle(.red)
                        }
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
        .navigationTitle("Mes reçus")
        .masqueSiCapture()
    }
}
#endif
