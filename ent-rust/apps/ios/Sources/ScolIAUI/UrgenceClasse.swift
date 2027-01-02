#if os(iOS)
import ScolIACore
import SwiftUI

/// « Urgence en classe » sur la feuille d'appel : deux gestes (le bouton, puis « Prévenir maintenant »).
struct BoutonUrgenceClasse: View {
    let modele: AppModele
    @State private var ouvert = false
    @State private var lieu = ""
    @State private var envoi = false
    @State private var resultat: String?

    var body: some View {
        Button("Urgence en classe", role: .destructive) { resultat = nil; ouvert = true }
            .accessibilityIdentifier("urgence-classe")
            .sheet(isPresented: $ouvert) {
                NavigationStack {
                    Form {
                        Text("L'infirmerie et la vie scolaire sont prévenues immédiatement. " + UrgenceClasse.secours)
                        TextField("Salle ou lieu", text: $lieu)
                        Button("Prévenir maintenant", role: .destructive) { Task { await alerter() } }
                            .disabled(envoi || lieu.trimmingCharacters(in: .whitespaces).isEmpty)
                        if let r = resultat { Text(r).foregroundStyle(.red) }
                    }
                    .navigationTitle("Urgence en classe")
                    .toolbar { Button("Fermer") { ouvert = false } }
                }
            }
    }

    private func alerter() async {
        envoi = true
        defer { envoi = false }
        do {
            let u = try await modele.client!.urgenceClasse(lieu: lieu.trimmingCharacters(in: .whitespaces))
            resultat = UrgenceClasse.compteRendu(u)
        } catch {
            resultat = "L'alerte n'est pas partie. Appelez le 112 et l'accueil."
        }
    }
}
#endif
