#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranOrientation = EcranDeclare(.orientation) { EcranOrientation(modele: $0.modele, profil: $0.espace.profil, eleveId: $0.me.eleveId) }

/// Orientation (socle 37), lecture seule : l'élève, ou la famille pour chacun de ses enfants, suit la rencontre obligatoire et les
/// entretiens d'orientation. Les points abordés ne sont jamais montrés ; les suites seulement si l'équipe les a partagées.
/// Aucune saisie : tout ce qui écrit reste sur le web (D-003). 403 et 404 sans oracle.
struct EcranOrientation: View {
    let modele: AppModele
    let profil: Profil
    let eleveId: String?

    var body: some View {
        List {
            if profil == .famille {
                AvecEnfants(modele: modele) { SuiviOrientation(modele: modele, eleve: $0.id) }
            } else if let id = eleveId {
                SuiviOrientation(modele: modele, eleve: id)
            } else {
                Text("Aucun suivi d'orientation pour ce compte.")
            }
        }
        .navigationTitle("Orientation")
    }
}

private struct SuiviOrientation: View {
    let modele: AppModele
    let eleve: String

    var body: some View {
        Section("Rencontre obligatoire") {
            Chargeur(modele: modele, cle: "orientation-rencontres-\(eleve)", charger: {
                do { return direct(try await modele.client!.rencontresOrientation(eleve)) }
                catch ErreurApi.interdit { return direct([RencontreOrientation]()) }
                catch ErreurApi.introuvable { return direct([RencontreOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune rencontre prévue.") }
                ForEach(liste) { r in
                    Ligne(titre: Orientation.libelleRencontre(r.etat),
                          detail: [(r.faiteLe ?? r.prevueLe).map { dateFr($0) }, r.motif].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "))
                }
            }
        }
        Section("Entretiens d'orientation") {
            Chargeur(modele: modele, cle: "orientation-entretiens-\(eleve)", charger: {
                do { return direct(try await modele.client!.entretiensOrientation(eleve)) }
                catch ErreurApi.interdit { return direct([EntretienOrientation]()) }
                catch ErreurApi.introuvable { return direct([EntretienOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun entretien.") }
                ForEach(liste) { e in
                    Ligne(titre: e.motif,
                          detail: [(e.tenuLe ?? e.prevuLe).map { dateFr($0) }, e.lieu, Orientation.suitesVisibles(e).map { "Suites : \($0)" }]
                              .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "),
                          droite: Orientation.libelleEntretien(e.etat))
                }
            }
        }
    }
}
#endif
