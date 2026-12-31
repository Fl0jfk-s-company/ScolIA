#if os(iOS)
import ScolIACore
import SwiftUI

/// La liste du jour de l'accueil, miroir de `AccueilJour.kt` : qui est attendu, pour qui, et noter son arrivée.
struct EcranAccueilJour: View {
    let modele: AppModele
    @State private var version = 0
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        List {
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "accueil-jour-\(version)", charger: {
                Lecture(valeur: try await modele.client!.accueilJour(), horsLigne: false, horodatage: Date())
            }) { jour, _ in
                if jour.elements.isEmpty { Text("Personne n'est attendu aujourd'hui.") }
                ForEach(Array(jour.elements.enumerated()), id: \.offset) { _, a in
                    Ligne(titre: AccueilMobile.titre(a), detail: AccueilMobile.detail(a), droite: AccueilMobile.etat(a))
                    if let id = a.rdvId, AccueilMobile.peutNoter(a) {
                        Button("Est arrivé") { arrive(id) }.disabled(envoi)
                    }
                }
            }
        }
        .navigationTitle("Accueil du jour")
        .masqueSiCapture()
    }

    private func arrive(_ id: String) {
        erreur = nil
        envoi = true
        Task { @MainActor in
            defer { envoi = false }
            do {
                try await modele.client!.noterArrivee(id)
                version += 1
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
