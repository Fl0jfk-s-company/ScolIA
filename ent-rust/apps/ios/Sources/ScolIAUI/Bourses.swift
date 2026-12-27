#if os(iOS)
import ScolIACore
import SwiftUI

let ecranBourses = EcranDeclare(.bourses) { EcranBourses(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Bourses et aides (socle 26), miroir de `Bourses.kt` : décisions de bourse, primes et aides locales des enfants, en lecture
/// seule. Le serveur ne montre que ce que la famille a le droit de lire. Rien en cache hors ligne.
struct EcranBourses: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "bourses", charger: {
                let client = modele.client!
                return direct((try await client.mesBourses(), try await client.mesAides()))
            }) { donnees, _ in
                let (dossiers, aides) = donnees
                if Bourses.vide(dossiers, aides) {
                    Text("Aucune bourse ni aide pour vos enfants. Le secrétariat saisit les dossiers déposés.")
                }
                ForEach(dossiers) { d in
                    VStack(alignment: .leading, spacing: 2) {
                        Text("\(d.elevePrenom) \(d.eleveNom) — \(d.anneeScolaire)").font(Academie.police(.headline))
                        Text("\(d.campagneLibelle) : \(d.statutLibelle)")
                        ForEach(Bourses.lignes(d), id: \.self) { Text($0).font(Academie.police(.subheadline)).foregroundStyle(.secondary) }
                    }
                    .accessibilityElement(children: .combine)
                }
                if !aides.primes.isEmpty || !aides.aidesLocales.isEmpty {
                    Section("Primes et aides locales") {
                        ForEach(Array(aides.primes.enumerated()), id: \.offset) { Text(Bourses.libellePrime($0.element)) }
                        ForEach(Array(aides.aidesLocales.enumerated()), id: \.offset) { Text(Bourses.libelleAide($0.element)) }
                    }
                }
            }
        }
        .navigationTitle("Bourses")
        .masqueSiCapture()
    }
}
#endif
