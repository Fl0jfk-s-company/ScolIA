#if os(iOS)
import ScolIACore
import SwiftUI

/// Clés détenues et casier attribué au compte (socle 44, RM5). Lecture seule.
struct EcranMesCles: View {
    let modele: AppModele

    var body: some View {
        Chargeur(modele: modele, cle: "mes-cles", charger: {
            Lecture(valeur: try await modele.client!.mesCles(), horsLigne: false, horodatage: Date())
        }) { m, _ in
            List {
                Section("Mes clés") {
                    if m.cles.isEmpty { Text("Aucune clé à votre nom.") }
                    ForEach(m.cles) { c in
                        VStack(alignment: .leading) {
                            Ligne(titre: "\(c.libelle) (\(c.etiquette))", detail: "À rendre le \(dateFr(c.retourPrevu))")
                            if !MaterielCles.detailCle(c).isEmpty { Text(MaterielCles.detailCle(c)).font(.footnote) }
                        }
                    }
                }
                Section("Mon casier") {
                    if m.casiers.isEmpty { Text("Aucun casier à votre nom.") }
                    ForEach(m.casiers) { c in
                        Ligne(titre: "Casier \(c.numero)",
                              detail: [c.lieuLibelle, MaterielCles.libelleFermeture(c.fermeture), "depuis le \(dateFr(c.du))"]
                                  .compactMap { $0 }.joined(separator: " · "))
                    }
                }
            }
        }
        .navigationTitle("Mes clés et mon casier")
    }
}
#endif
