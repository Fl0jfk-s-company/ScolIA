#if os(iOS)
import ScolIACore
import SwiftUI

/// Sorties et voyages (socle 42), miroir de `Sorties.kt`, en lecture seule : dates, destination, point de rendez-vous et
/// situation de chaque enfant inscrit. L'inscription, les autorisations et les paiements se font sur le web.
/// Rien en cache hors ligne.
struct EcranSorties: View {
    let modele: AppModele
    @State private var ouverte: String?

    var body: some View {
        if let id = ouverte {
            DetailSortie(modele: modele, id: id) { ouverte = nil }
        } else {
            liste
        }
    }

    private var liste: some View {
        List {
            Chargeur(modele: modele, cle: "sorties-famille", charger: {
                Lecture(valeur: Sorties.ordonner(try await modele.client!.sortiesFamille()), horsLigne: false, horodatage: Date())
            }) { sorties, _ in
                if sorties.isEmpty { Text("Aucune sortie ni voyage à venir.") }
                ForEach(sorties) { s in
                    Button { ouverte = s.sortieId } label: {
                    VStack(alignment: .leading) {
                        Ligne(titre: Sorties.titre(s), detail: Sorties.detail(s))
                        ForEach(Sorties.complements(s), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                    }
                    }
                    .buttonStyle(.plain)
                }
            }
            Section { Text(Sorties.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
        .navigationTitle("Sorties et voyages")
        .masqueSiCapture()
    }
}

/// Détail d'une sortie pour la famille : destination, dates, programme, coût, places, documents demandés.
private struct DetailSortie: View {
    let modele: AppModele
    let id: String
    let retour: () -> Void

    var body: some View {
        List {
            Section { Button("Retour aux sorties", action: retour) }
            Chargeur(modele: modele, cle: "sortie-detail-\(id)", charger: {
                Lecture(valeur: try await modele.client!.detailSortieFamille(id), horsLigne: false, horodatage: Date())
            }) { d, _ in
                Section(d.titre) {
                    ForEach(Sorties.lignesDetail(d), id: \.self) { Text($0) }
                }
                if !d.etapes.isEmpty {
                    Section("Programme") {
                        ForEach(Array(d.etapes.enumerated()), id: \.offset) { _, e in Text(Sorties.ligneEtape(e)) }
                    }
                }
                NavigationLink("Informations, réponses et documents") { EcranSortieEnFamille(modele: modele, id: id) }
            }
            Section { Text(Sorties.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
        .navigationTitle("Sortie")
        .masqueSiCapture()
    }
}

/// Écran du module (registre).
let ecranSorties = EcranDeclare(.sorties) { EcranSorties(modele: $0.modele) }
#endif
