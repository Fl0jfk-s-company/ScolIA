#if os(iOS)
import ScolIACore
import SwiftUI

let ecranEquipeEnfant = EcranDeclare(.equipeEnfant) { EcranEquipeEnfant(modele: $0.modele, me: $0.me, espace: $0.espace) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// L'équipe d'un élève (personnels, socle 6, lot P12), miroir d'`EquipeEnfant.kt` (Android) : qui enseigne quoi et qui est
/// professeur principal. Noms prévus pour les familles, jamais de coordonnées. Rien n'est gardé hors ligne.
struct EcranEquipeEnfant: View {
    let modele: AppModele
    let me: Me
    let espace: Espace

    var body: some View {
        Group {
            switch espace.profil {
            case .eleve:
                if let id = me.eleveId { Equipe(modele: modele, eleveId: id) } else { Text("Compte élève non lié.") }
            default:
                AvecEnfants(modele: modele) { e in Equipe(modele: modele, eleveId: e.id) }
            }
        }
        .navigationTitle("Les enseignants")
    }
}

private struct Equipe: View {
    let modele: AppModele
    let eleveId: String

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "equipe-\(eleveId)", charger: { direct(try await modele.client!.equipeDeLEleve(eleveId)) }) { e, _ in
                Section {
                    if e.membres.isEmpty { Text(EquipeEnfant.vide) }
                    ForEach(EquipeEnfant.trier(e.membres)) { m in Ligne(titre: EquipeEnfant.nom(m), detail: EquipeEnfant.roles(m)) }
                }
            }
        }
    }
}
#endif
