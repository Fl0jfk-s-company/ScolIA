#if os(iOS)
import ScolIACore
import SwiftUI

/// Compétences de l'enfant (socle 22), miroir de `CompetencesFamille.kt`, en lecture seule : positionnements publiés,
/// du plus récent au plus ancien.
struct EcranCompetences: View {
    let modele: AppModele

    var body: some View {
        AvecEnfants(modele: modele, rubrique: "notes") { enfant in
            List {
                Chargeur(modele: modele, cle: "competences-\(enfant.id)", charger: {
                    Lecture(valeur: CompetencesFamille.ordonner(try await modele.client!.positionnementsEleve(enfant.id)), horsLigne: false, horodatage: Date())
                }) { l, _ in
                    if l.isEmpty { Text("Aucun positionnement publié pour \(enfant.prenom).") }
                    ForEach(l) { p in
                        Ligne(titre: p.elementLibelle, detail: CompetencesFamille.detail(p), droite: CompetencesFamille.resultat(p))
                    }
                }
                Section { Text(CompetencesFamille.mention).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            }
        }
        .navigationTitle("Compétences")
        .masqueSiCapture()
    }
}

/// Écran du module (registre).
let ecranCompetences = EcranDeclare(.competences) { EcranCompetences(modele: $0.modele) }
#endif
