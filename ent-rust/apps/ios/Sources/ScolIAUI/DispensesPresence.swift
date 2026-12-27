#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « Dispenses de présence » (une ligne dans `RegistreEcrans`).
let ecranDispensesPresence = EcranDeclare(DispensesPresenceModule.dispensesPresence) { EcranDispensesPresence(modele: $0.modele) }

/// Dispenses de présence (socle 12, AS8), miroir de `DispensesPresence.kt`, lecture seule : pour chaque enfant, les dispenses
/// décidées par l'établissement. Aucune donnée de santé ; la demande d'une dispense se fait sur le web.
struct EcranDispensesPresence: View {
    let modele: AppModele

    var body: some View {
        List {
            Text(DispensesPresence.rappel).font(Academie.police(.footnote))
            Chargeur(modele: modele, cle: "dispenses-enfants", charger: {
                direct(try await modele.client!.mesEnfants())
            }) { enfants, _ in
                if enfants.isEmpty { Text("Aucun enfant n'est rattaché à votre compte.") }
                ForEach(enfants) { enfant in
                    DispensesEnfant(modele: modele, eleveId: enfant.id, prenom: enfant.prenom)
                }
            }
        }
        .navigationTitle("Dispenses de présence")
        .masqueSiCapture()
    }
}

private struct DispensesEnfant: View {
    let modele: AppModele
    let eleveId: String
    let prenom: String

    var body: some View {
        Chargeur(modele: modele, cle: "dispenses#\(eleveId)", charger: {
            direct(try await modele.client!.dispensesPresenceFamille(eleveId))
        }) { liste, _ in
            Section(prenom) {
                let lignes = DispensesPresence.tri(liste)
                if lignes.isEmpty {
                    Text(DispensesPresence.messageVide)
                } else {
                    ForEach(lignes, id: \.id) { d in
                        Text(DispensesPresence.ligne(d))
                    }
                }
            }
        }
    }
}
#endif
