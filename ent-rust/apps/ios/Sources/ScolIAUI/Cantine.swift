#if os(iOS)
import ScolIACore
import SwiftUI

/// Menus de la cantine (socle 40), miroir de `Cantine.kt`, en lecture seule : la semaine, jour par jour, avec la semaine
/// précédente et la suivante. Seuls les menus publiés s'affichent.
struct EcranCantine: View {
    let modele: AppModele
    @State private var decalage = 0
    private let aujourdhui = Cantine.aujourdhui()

    var body: some View {
        let s = Cantine.semaine(aujourdhui, decalage: decalage)
        List {
            Section {
                HStack {
                    Button("Semaine précédente") { decalage -= 1 }
                    Spacer()
                    Button("Semaine suivante") { decalage += 1 }
                }
                .buttonStyle(.bordered)
                Text(Cantine.libelleSemaine(s.debut)).font(Academie.police(.headline))
            }
            Chargeur(modele: modele, cle: "menus-cantine-\(s.debut)", charger: {
                Lecture(valeur: Cantine.publies(try await modele.client!.menusCantine(debut: s.debut, fin: s.fin)), horsLigne: false, horodatage: Date())
            }) { menus, _ in
                if menus.isEmpty { Text("Aucun menu publié pour cette semaine.") }
                ForEach(menus) { m in
                    Section(Cantine.libelleJour(m.jour)) {
                        ForEach(Cantine.lignes(m), id: \.self) { Text($0) }
                    }
                }
            }
            Section { Text(Cantine.mention).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
        .navigationTitle("Menus de la cantine")
        .masqueSiCapture()
    }
}

/// Écran du module (registre).
let ecranCantine = EcranDeclare(.cantine) { EcranCantine(modele: $0.modele) }
#endif
