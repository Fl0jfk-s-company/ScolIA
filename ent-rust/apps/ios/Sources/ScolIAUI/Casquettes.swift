#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// « Changer d'espace » dans « Mon compte » (personnels, socle 6, PRS-29), miroir de `Casquettes.kt` (Android) : un professeur qui
/// est aussi parent passe d'un espace à l'autre sans se déconnecter. N'apparaît que si le compte a plusieurs espaces. On relit
/// ensuite l'identité et les droits, et les lectures gardées de l'autre espace sont purgées.
struct SectionCasquettes: View {
    let modele: AppModele
    @State private var enCours = false
    @State private var erreur: String?

    var body: some View {
        // Facultatif : sans réponse, « Mon compte » reste utilisable et la section n'apparaît pas.
        Chargeur(modele: modele, cle: "casquettes", charger: { direct((try? await modele.client?.casquettes()) ?? CasquettesSession()) }) { s, _ in
            let autres = Casquettes.autres(s)
            if !autres.isEmpty {
                Section("Changer d'espace") {
                    ForEach(autres) { c in
                        Button(Casquettes.action(c)) { basculer(c) }
                            .frame(minHeight: 44)
                            .disabled(enCours)
                            .accessibilityIdentifier("casquette-\(c.code)")
                    }
                    if let e = erreur { MessageErreur(texte: e) }
                }
            }
        }
    }

    private func basculer(_ c: Casquette) {
        guard let client = modele.client, !enCours else { return }
        enCours = true
        erreur = nil
        Task { @MainActor in
            defer { enCours = false }
            do {
                _ = try await client.basculerCasquette(c.code)
                modele.reprendre()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
