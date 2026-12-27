#if os(iOS)
import ScolIACore
import SwiftUI

/// « Appeler la famille » sur la fiche élève (socle 4, A11), miroir de `AppelFamille.kt`. Rien n'est chargé sans demande ;
/// lecture directe, aucun numéro gardé sur l'appareil.
struct AppelerFamille: View {
    let modele: AppModele
    let eleveId: String
    @Environment(\.openURL) private var ouvrir
    @State private var motif: String?

    var body: some View {
        Section("Appeler la famille") {
            Button("Urgence") { motif = AppelFamille.urgence }.accessibilityIdentifier("appel-famille-urgence")
            Button("Pour une absence") { motif = AppelFamille.absence }.accessibilityIdentifier("appel-famille-absence")
        }
        .buttonStyle(.borderless)
        if let choisi = motif {
            Section {
                Chargeur(modele: modele, cle: "joignables-\(eleveId)-\(choisi)", charger: {
                    do { return Lecture(valeur: Optional(try await modele.client!.joignables(eleveId, motif: choisi)), horsLigne: false, horodatage: Date()) }
                    catch ErreurApi.interdit { return Lecture(valeur: Optional<Joignables>.none, horsLigne: false, horodatage: Date()) }
                    catch ErreurApi.introuvable { return Lecture(valeur: Optional<Joignables>.none, horsLigne: false, horodatage: Date()) }
                }) { j, _ in
                    if let j { ordre(j) } else { Text("Information non disponible.") }
                }
            }
        }
    }

    @ViewBuilder
    private func ordre(_ j: Joignables) -> some View {
        ForEach(AppelFamille.avertissements(j), id: \.self) { Text($0).font(Academie.police(.footnote)) }
        if !j.aNePasAppeler.isEmpty {
            Text("Ne pas appeler").font(Academie.police(.headline)).foregroundStyle(.red)
            ForEach(j.aNePasAppeler, id: \.nom) { Text("\($0.nom) : \($0.raison)").foregroundStyle(.red) }
        }
        if j.contacts.isEmpty { Text(AppelFamille.messagePersonne) }
        ForEach(j.contacts, id: \.rang) { c in
            VStack(alignment: .leading, spacing: 4) {
                Text("\(c.rang). \(c.nom)").font(Academie.police(.headline))
                Text(AppelFamille.detail(c)).font(Academie.police(.subheadline))
                ForEach(c.mentions, id: \.self) { Text($0).font(Academie.police(.footnote)) }
                if !c.plages.isEmpty { Text("Joignable : \(c.plages.joined(separator: " ; "))").font(Academie.police(.footnote)) }
                ForEach(AppelFamille.numeros(c), id: \.self) { n in
                    Button("Appeler \(n)") {
                        if let url = URL(string: QuiAppeler.lienTel(n)) { ouvrir(url) }
                    }
                    .buttonStyle(.bordered)
                }
            }
        }
    }
}
#endif
