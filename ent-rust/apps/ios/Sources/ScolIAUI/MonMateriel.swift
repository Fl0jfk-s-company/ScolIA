#if os(iOS)
import ScolIACore
import SwiftUI

/// Matériel prêté à l'élève, ou aux enfants du compte famille, avec la date de retour. Lecture seule.
struct EcranMonMateriel: View {
    let modele: AppModele

    var body: some View {
        Chargeur(modele: modele, cle: "mon-materiel", charger: {
            Lecture(valeur: try await modele.client!.monMateriel(), horsLigne: false, horodatage: Date())
        }) { prets, _ in
            List {
                if prets.isEmpty { Text("Aucun matériel prêté.") }
                ForEach(prets) { p in
                    Ligne(titre: MonMateriel.titre(p),
                          detail: "\(p.etiquette) · à rendre le \(dateFr(p.retourPrevu))" + (p.enRetard ? " · en retard" : ""))
                }
            }
        }
        .navigationTitle("Mon matériel")
    }
}
#endif
