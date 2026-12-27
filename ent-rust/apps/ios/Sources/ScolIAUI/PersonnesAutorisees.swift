#if os(iOS)
import ScolIACore
import SwiftUI

/// Personnes autorisées et contacts d'urgence de l'enfant (socle 4), miroir de `PersonnesAutorisees.kt`, en lecture seule.
/// Les changements passent par le secrétariat. Rien en cache hors ligne (coordonnées de tiers).
struct EcranPersonnesAutorisees: View {
    let modele: AppModele

    var body: some View {
        AvecEnfants(modele: modele) { enfant in
            List {
                Chargeur(modele: modele, cle: "contacts-\(enfant.id)", charger: {
                    Lecture(valeur: PersonnesAutorisees.ordonner(try await modele.client!.contactsEleve(enfant.id)), horsLigne: false, horodatage: Date())
                }) { contacts, _ in
                    if contacts.isEmpty { Text("Aucune personne enregistrée pour \(enfant.prenom).") }
                    ForEach(contacts) { c in
                        Ligne(titre: PersonnesAutorisees.nom(c), detail: PersonnesAutorisees.detail(c), droite: PersonnesAutorisees.telephones(c).first)
                    }
                    Section { Text(PersonnesAutorisees.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                }
            }
        }
        .navigationTitle("Personnes autorisées")
        .masqueSiCapture()
    }
}

/// Écran du module (registre).
let ecranPersonnesAutorisees = EcranDeclare(.personnesAutorisees) { EcranPersonnesAutorisees(modele: $0.modele) }
#endif
