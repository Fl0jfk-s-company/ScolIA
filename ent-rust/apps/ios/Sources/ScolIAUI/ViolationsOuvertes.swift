#if os(iOS)
import ScolIACore
import SwiftUI

let ecranViolationsOuvertes = EcranDeclare(.violationsOuvertes) { EcranViolationsOuvertes(modele: $0.modele) }

// Direction et référents (socle 27, §18.3), miroir de `ViolationsOuvertes.kt` (Android). Lecture seule.

struct EcranViolationsOuvertes: View {
    let modele: AppModele

    var body: some View {
        List {
            Section { Text(ViolationsOuvertes.mention).font(Academie.police(.footnote)) }
            Chargeur(modele: modele, cle: "violations-ouvertes", charger: {
                let lues = ViolationsOuvertes.ouvertes(try await modele.client!.violationsOuvertes())
                return Lecture(valeur: lues, horsLigne: false, horodatage: Date())
            }) { violations, _ in
                if violations.isEmpty { Text(ViolationsOuvertes.aucune) }
                ForEach(violations) { v in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(ViolationsOuvertes.titre(v)).font(Academie.police(.headline))
                        Text(ViolationsOuvertes.horloge(v)).foregroundStyle(ViolationsOuvertes.urgent(v) ? Color.red : Color.primary)
                        Text(ViolationsOuvertes.detail(v)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
        .navigationTitle("Violations de données")
    }
}
#endif
