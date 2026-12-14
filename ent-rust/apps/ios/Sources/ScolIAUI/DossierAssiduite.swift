#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « Dossier d'assiduité » (une ligne dans `RegistreEcrans`).
let ecranDossierAssiduite = EcranDeclare(DossierAssiduiteModule.dossierAssiduite) { EcranDossierAssiduite(modele: $0.modele) }

/// Dossier d'assiduité (socle 12, AS9b), miroir de `DossierAssiduite.kt`, lecture seule : pour chaque enfant, les entretiens,
/// engagements et suites que la vie scolaire a ouverts à la famille. Le serveur ne renvoie ni note interne ni nom d'auteur.
struct EcranDossierAssiduite: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "dossier-assiduite-enfants", charger: {
                direct(try await modele.client!.mesEnfants())
            }) { enfants, _ in
                if enfants.isEmpty { Text("Aucun enfant n'est rattaché à votre compte.") }
                ForEach(enfants) { enfant in
                    DossierEnfant(modele: modele, eleveId: enfant.id)
                }
            }
        }
        .navigationTitle("Dossier d'assiduité")
        .masqueSiCapture()
    }
}

private struct DossierEnfant: View {
    let modele: AppModele
    let eleveId: String

    var body: some View {
        Chargeur(modele: modele, cle: "dossier-assiduite#\(eleveId)", charger: {
            direct(try await modele.client!.dossierAssiduiteFamille(eleveId))
        }) { dossier, _ in
            Section(DossierAssiduite.titre(dossier)) {
                let lignes = DossierAssiduite.chronologie(dossier)
                if lignes.isEmpty {
                    Text(DossierAssiduite.messageVide)
                } else {
                    ForEach(Array(lignes.enumerated()), id: \.offset) { _, e in
                        Text(DossierAssiduite.ligne(e))
                    }
                }
            }
        }
    }
}
#endif
