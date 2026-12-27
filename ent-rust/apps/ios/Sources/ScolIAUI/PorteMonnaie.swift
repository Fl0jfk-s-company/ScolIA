#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranPorteMonnaie = EcranDeclare(.porteMonnaie) { EcranPorteMonnaie(modele: $0.modele) }

/// Porte-monnaie de cantine (socle 25, P9), miroir de `PorteMonnaie.kt` (écran Android) : solde de l'élève ou de ses enfants, avec une
/// alerte (jamais un blocage : le repas est toujours servi, R-F20). Un élève ne voit que son solde. Lecture seule.
struct EcranPorteMonnaie: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "porte-monnaie", charger: {
                direct(try await modele.client!.monPorteMonnaie())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun porte-monnaie : la cantine n'est pas gérée ainsi pour ce compte.") }
                ForEach(PorteMonnaie.ordonnes(liste)) { p in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(p.eleveLibelle).font(Academie.police(.headline))
                        Text(Recus.euros(p.soldeCentimes)).font(Academie.police(.title2))
                        Text(PorteMonnaie.libelleEtat(p.etat))
                            .font(Academie.police(.subheadline))
                            .foregroundStyle(PorteMonnaie.enAlerte(p) ? Color.red : Color.secondary)
                        ForEach(p.mouvements) { m in
                            Text(PorteMonnaie.ligne(m)).font(Academie.police(.footnote))
                        }
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
        .navigationTitle("Porte-monnaie cantine")
        .masqueSiCapture()
    }
}
#endif
