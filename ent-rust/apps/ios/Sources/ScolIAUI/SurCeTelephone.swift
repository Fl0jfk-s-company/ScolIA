#if os(iOS)
import SwiftUI
import ScolIACore

/// MB7 : « ce qui est sur le téléphone » (données autorisées hors ligne, jusqu'à quand, gestes non envoyés, tout effacer).
struct SectionSurCeTelephone: View {
    let modele: AppModele
    @State private var confirmer = false
    @State private var rechargement = 0

    var body: some View {
        let attente = modele.gestesNonEnvoyes()
        Section("Sur ce téléphone") {
            if attente > 0 { Text("\(attente) geste(s) enregistré(s) sur ce téléphone, pas encore envoyé(s).") }
            Chargeur(modele: modele, cle: "baux#\(rechargement)", charger: { Lecture(valeur: try await modele.client!.mesBaux(), horsLigne: false, horodatage: Date()) }) { baux, _ in
                if baux.isEmpty { Text("Aucune donnée autorisée hors ligne.") }
                ForEach(baux) { b in Ligne(titre: b.libelle, detail: "jusqu'au \(dateFr(b.expireLe))") }
            }
            Button("Effacer les données de ce téléphone", role: .destructive) { confirmer = true }
        }
        .confirmationDialog("Effacer les données ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Effacer", role: .destructive) { modele.effacerHorsLigne(); rechargement += 1 }
        } message: {
            Text("Les lectures gardées hors ligne sont effacées." + (attente > 0 ? " Attention : \(attente) geste(s) non envoyé(s) seront perdus." : ""))
        }
    }
}
#endif
