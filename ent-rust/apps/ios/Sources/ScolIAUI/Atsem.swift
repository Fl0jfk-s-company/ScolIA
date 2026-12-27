#if os(iOS)
import ScolIACore
import SwiftUI

// Premier degré (socle 50, L35) : « Ma classe » de l'ATSEM. Lecture seule : prénoms et noms des élèves de ses classes, rien d'autre.
// Aucun droit ajouté par l'appli ; lecture à chaque ouverture auprès du serveur (jamais le cache hors ligne), contenu masqué pendant
// une recopie d'écran.

let ecranAtsem = EcranDeclare(.atsem) { EcranAtsem(modele: $0.modele) }

struct EcranAtsem: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "atsem-classes", charger: {
                var classes: [ClasseAtsem]?
                do { classes = Atsem.ordonnees(try await modele.client!.classesAtsem()) } catch ErreurApi.interdit { classes = [] } // personne non affectée comme ATSEM aujourd'hui : refusée par le serveur
                return Lecture(valeur: classes, horsLigne: false, horodatage: Date())
            }) { (classes: [ClasseAtsem]?, _) in
                if let classes {
                    if classes.isEmpty {
                        Text(Atsem.aucuneClasse)
                    } else {
                        Section { Text(Atsem.rappel).font(.footnote) }
                        ForEach(classes) { c in
                            Section("\(c.libelle) : \(Atsem.resume(c))") {
                                ForEach(Array(c.eleves.enumerated()), id: \.offset) { _, e in
                                    Text(Atsem.nomComplet(e))
                                }
                            }
                        }
                    }
                } else {
                    Text(Atsem.indisponible)
                }
            }
        }
        .navigationTitle("Ma classe")
        .masqueSiCapture()
    }
}
#endif
