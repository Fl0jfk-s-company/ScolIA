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
            Section { Text(Pilotage.mention).font(.footnote).foregroundStyle(.secondary) }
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

    /// Année courante, période ouverte (idempotent) puis tableau : un seul enchaînement, rechargé quand la nature ou le profil change.
    private func charger() async throws -> Resultat {
        let client = modele.client!
        guard let annee = Pilotage.anneeCourante(try await client.anneesPilotage()) else { return Resultat(tableau: nil, refus: Pilotage.aucuneAnnee) }
        guard let b = Pilotage.bornes(nature, annee, jour) else { return Resultat(tableau: nil, refus: Pilotage.horsAnnee) }
        let periode = try await modele.cles.executer(Pilotage.intention(nature, jour)) { (k: String) async throws -> PeriodePilotage in
            try await client.ouvrirPeriodePilotage(annee, nature: nature, debut: b.debut, fin: b.fin, cle: k)
        }
        return Resultat(tableau: try await client.tableauPilotage(profil, periode.id), refus: nil)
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
                if let v = valeurs.first, !Pilotage.calculeLe(v).isEmpty { Text(Pilotage.calculeLe(v)).font(.footnote).foregroundStyle(.secondary) }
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
