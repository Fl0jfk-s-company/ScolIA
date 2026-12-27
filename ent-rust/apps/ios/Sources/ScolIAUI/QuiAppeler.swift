#if os(iOS)
import ScolIACore
import SwiftUI

let ecranQuiAppeler = EcranDeclare(.quiAppeler) { EcranQuiAppeler(modele: $0.modele) }

/// Chercher un service ou un collègue et l'appeler d'un geste, miroir de `QuiAppeler.kt`.
struct EcranQuiAppeler: View {
    let modele: AppModele
    @Environment(\.openURL) private var ouvrir
    @State private var saisie = ""

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "qui-appeler", charger: {
                Lecture(valeur: try await modele.client!.numerosTelephone(), horsLigne: false, horodatage: Date())
            }) { l, _ in
                let trouves = QuiAppeler.chercher(l, saisie)
                if trouves.isEmpty {
                    Text("Aucun numéro trouvé.").accessibilityIdentifier("qui-appeler-vide")
                }
                ForEach(trouves) { n in
                    Section(n.libelle) {
                        if let poste = n.poste { Text("Poste \(poste)").font(Academie.police(.footnote)) }
                        ForEach(QuiAppeler.appelables(n), id: \.titre) { a in bouton(a) }
                    }
                }
            }
            Section("Urgences") {
                ForEach(QuiAppeler.urgences, id: \.numero) { a in bouton(a) }
            }
        }
        .searchable(text: $saisie, prompt: "Qui cherchez-vous ?")
        .navigationTitle("Qui appeler ?")
    }

    private func bouton(_ a: Appelable) -> some View {
        Button("\(a.titre) : \(a.numero)") {
            if let url = URL(string: QuiAppeler.lienTel(a.numero)) { ouvrir(url) }
        }
    }
}
#endif
