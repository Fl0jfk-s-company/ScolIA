#if os(iOS)
import ScolIACore
import SwiftUI

let ecranPilotage = EcranDeclare(.pilotage) { EcranPilotage(modele: $0.modele) }

// « Pilotage » (socle 47), miroir de `Pilotage.kt`, lecture seule : période, profil, tuiles et valeurs, comparaison à l'an dernier.
// Le serveur masque : une cellule masquée n'a aucun nombre dans la réponse, l'appli affiche « — » et la raison. Rien hors ligne.

struct EcranPilotage: View {
    let modele: AppModele
    @State private var nature = "mois"
    @State private var profil = "direction"
    private let jour = Internat.jourIso(Date())

    var body: some View {
        List {
            Section { Text(Pilotage.mention).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            Section {
                Picker("Période", selection: $nature) { ForEach(Pilotage.natures, id: \.code) { Text($0.libelle).tag($0.code) } }
                Picker("Profil", selection: $profil) { ForEach(Pilotage.profils, id: \.code) { Text($0.libelle).tag($0.code) } }
            }
            Chargeur(modele: modele, cle: "pilotage-\(nature)-\(profil)-\(jour)", charger: {
                Lecture(valeur: try await charger(), horsLigne: false, horodatage: Date())
            }) { resultat, _ in
                if let refus = resultat.refus {
                    Text(refus)
                } else if let t = resultat.tableau, let tuiles = t.tuiles, !tuiles.isEmpty {
                    AlertesVue(modele: modele, tableau: t)
                    ForEach(Pilotage.trier(tuiles)) { TuileVue(modele: modele, t: $0, periode: t.periodeId) }
                } else {
                    Text(Pilotage.tableauVide)
                }
            }
        }
        .navigationTitle("Pilotage")
        .masqueSiCapture()
    }

    private struct Resultat: Equatable { let tableau: TableauPilotage?; let refus: String? }

    /// Période existante du jour pour la nature choisie (lecture seule : aucune période n'est créée), puis tableau du profil.
    private func charger() async throws -> Resultat {
        let client = modele.client!
        guard let periode = Pilotage.periodeDuJour(try await client.periodesPilotage(nature), nature, jour) else { return Resultat(tableau: nil, refus: Pilotage.aucunePeriode) }
        return Resultat(tableau: try await client.tableauPilotage(profil, periode.id), refus: nil)
    }
}

/// Alertes non closes de la période, avant les tuiles : ce qui demande une action.
private struct AlertesVue: View {
    let modele: AppModele
    let tableau: TableauPilotage

    var body: some View {
        Chargeur(modele: modele, cle: "pilotage-alertes-\(tableau.periodeId)", charger: {
            Lecture(valeur: try await modele.client!.alertesPilotage(tableau.periodeId), horsLigne: false, horodatage: Date())
        }) { alertes, _ in
            ForEach(alertes.filter { $0.etat != "close" }) { a in
                Text(Pilotage.ligneAlerte(a, tableau.tuiles?.first { $0.code == a.indicateurCode }?.libelle)).foregroundStyle(.red)
            }
        }
    }
}

private struct TuileVue: View {
    let modele: AppModele
    let t: TuilePilotage
    let periode: String
    @State private var comparer = false

    var body: some View {
        Section(t.libelle) {
            if let valeurs = t.valeurs {
                ForEach(Array(valeurs.enumerated()), id: \.offset) { _, v in Text(Pilotage.ligne(v)) }
                if let v = valeurs.first, !Pilotage.calculeLe(v).isEmpty { Text(Pilotage.calculeLe(v)).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                Button(comparer ? "Masquer la comparaison" : "Comparer à l'an dernier") { comparer.toggle() }
                if comparer {
                    Chargeur(modele: modele, cle: "pilotage-comparaison-\(t.code)-\(periode)", charger: {
                        Lecture(valeur: try await modele.client!.comparaisonPilotage(t.code, periode), horsLigne: false, horodatage: Date())
                    }) { c, _ in
                        ForEach(Array(Pilotage.lignesComparaison(c).enumerated()), id: \.offset) { _, l in Text(l) }
                    }
                }
            } else {
                Text(Pilotage.nonDisponible)
            }
        }
    }
}
#endif
