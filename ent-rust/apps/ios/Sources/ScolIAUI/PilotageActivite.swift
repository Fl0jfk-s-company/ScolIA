#if os(iOS)
import ScolIACore
import SwiftUI

let ecranPilotageActivite = EcranDeclare(.pilotageActivite) { EcranPilotageActivite(modele: $0.modele) }
let ecranPilotageChiffres = EcranDeclare(.pilotageChiffres) { EcranPilotageChiffres(modele: $0.modele) }

// « Mon activité » et « L'établissement en chiffres » (socle 47), miroir de `PilotageActivite.kt`, lecture seule. Le serveur compte et
// applique les droits ; l'appli n'additionne, ne compare et ne masque rien. Rien hors ligne.

struct EcranPilotageActivite: View {
    let modele: AppModele

    var body: some View {
        List {
            Section { Text(PilotageActivite.mention).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            Chargeur(modele: modele, cle: "pilotage-mon-activite", charger: {
                Lecture(valeur: try await modele.client!.monActivite(), horsLigne: false, horodatage: Date())
            }) { activite, _ in
                ForEach(Array(PilotageActivite.lignes(activite).enumerated()), id: \.offset) { _, l in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(l.libelle).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                        Text(l.phrase)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            Section("Indicateurs collectifs des personnels") {
                Chargeur(modele: modele, cle: "pilotage-activite-collective", charger: {
                    Lecture(valeur: try await modele.client!.activiteCollective(), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    ForEach(liste) { a in
                        VStack(alignment: .leading, spacing: 4) {
                            Text("\(a.indicateur.libelle) : \(PilotageActivite.etat(a.indicateur).lowercased())")
                            ForEach(Array((a.valeurs ?? []).enumerated()), id: \.offset) { _, l in
                                Text(PilotageActivite.ligne(l)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Mon activité")
        .masqueSiCapture()
    }
}

struct EcranPilotageChiffres: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "pilotage-publications", charger: {
                Lecture(valeur: try await modele.client!.publicationsChiffres(), horsLigne: false, horodatage: Date())
            }) { pages, _ in
                if pages.isEmpty {
                    Text(PilotageChiffres.vide)
                } else {
                    ForEach(pages) { p in
                        Section(p.titre) {
                            Text(PilotageChiffres.entete(p)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                            if !p.presentation.isEmpty { Text(p.presentation) }
                            ForEach(p.chiffres) { Text(PilotageChiffres.ligne($0)) }
                        }
                    }
                }
            }
        }
        .navigationTitle("L'établissement en chiffres")
        .masqueSiCapture()
    }
}
#endif
