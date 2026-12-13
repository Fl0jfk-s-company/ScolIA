#if os(iOS)
import ScolIACore
import SwiftUI

/// Sorties et voyages (socle 42), miroir de `Sorties.kt`, en lecture seule : dates, destination, point de rendez-vous et
/// situation de chaque enfant inscrit. L'inscription, les autorisations et les paiements se font sur le web.
/// Rien en cache hors ligne.
struct EcranSorties: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "sorties-famille", charger: {
                Lecture(valeur: Sorties.ordonner(try await modele.client!.sortiesFamille()), horsLigne: false, horodatage: Date())
            }) { sorties, _ in
                if sorties.isEmpty { Text("Aucune sortie ni voyage à venir.") }
                ForEach(sorties) { s in
                    VStack(alignment: .leading) {
                        Ligne(titre: Sorties.titre(s), detail: Sorties.detail(s))
                        ForEach(Sorties.complements(s), id: \.self) { Text($0).font(.footnote).foregroundStyle(.secondary) }
                    }
                }
            }
            Section { Text(Sorties.mentionWeb).font(.footnote).foregroundStyle(.secondary) }
        }
        .navigationTitle("Sorties et voyages")
        .masqueSiCapture()
    }
}

/// Écran du module (registre).
let ecranSorties = EcranDeclare(.sorties) { EcranSorties(modele: $0.modele) }
#endif
