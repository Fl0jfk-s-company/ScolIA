#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranAttestations = EcranDeclare(.attestations) { EcranAttestations(modele: $0.modele) }

/// Attestations de paiement (socle 25, lot P10), miroir de `Attestations.kt` (écran Android). Lecture seule, rien en cache.
struct EcranAttestations: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mes-attestations", charger: {
                direct(try await modele.client!.mesAttestations())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune attestation n'a été délivrée à votre nom. Demandez-la à l'établissement ou sur le web.") }
                ForEach(Attestations.ordonnees(liste)) { a in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(Attestations.titre(a)).font(Academie.police(.headline))
                        Text(Attestations.periode(a)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                        ForEach(a.lignes) { l in
                            Text(Attestations.libelleLigne(l)).font(Academie.police(.footnote))
                        }
                        if let m = Attestations.alerteConformite(a) {
                            Text(m).font(Academie.police(.footnote)).foregroundStyle(.red)
                        }
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
        .navigationTitle("Mes attestations")
        .masqueSiCapture()
    }
}
#endif
