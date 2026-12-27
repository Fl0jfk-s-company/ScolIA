#if os(iOS)
import ScolIACore
import SwiftUI

/// Accueil : vérifier une carte de retrait (scan ou saisie), miroir de `CarteRetrait.kt`. Code et réponse en mémoire
/// seulement ; chaque vérification interroge le serveur.
struct EcranCarteRetrait: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var resultat: CarteVerifiee?
    @State private var erreur: String?
    @State private var envoi = false
    @State private var scan = false

    var body: some View {
        Form {
            Section {
                Button("Scanner la carte") { scan = true }.disabled(envoi).accessibilityIdentifier("carte-scanner")
                TextField("Ou saisir le code de la carte", text: $saisie)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .accessibilityIdentifier("carte-code")
                Button("Vérifier") { Task { await verifier(saisie) } }
                    .disabled(envoi || saisie.isEmpty)
                    .accessibilityIdentifier("carte-verifier")
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if let c = resultat {
                Section {
                    Text(CarteRetrait.libelleVerdict(c.verdict)).font(Academie.police(.headline))
                        .foregroundStyle(CarteRetrait.autorisee(c) ? Color.primary : Color.red)
                    Ligne(titre: "\(c.elevePrenom) \(c.eleveNom)", detail: c.classe)
                    Ligne(titre: "\(c.personnePrenom) \(c.personneNom)", detail: c.relation)
                    ForEach(CarteRetrait.alertes(c), id: \.self) { Text($0) }
                    if CarteRetrait.autorisee(c) { Text(CarteRetrait.messagePiece).font(Academie.police(.footnote)) }
                }
            }
        }
        .navigationTitle("Carte de retrait")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .sheet(isPresented: $scan) {
            ScannerQR(consigne: "Caméra : visez le QR code de la carte") { code in
                scan = false
                Task { await verifier(code) }
            }
        }
    }

    @MainActor
    private func verifier(_ brut: String) async {
        if envoi { return }
        resultat = nil
        erreur = nil
        guard let code = CarteRetrait.normaliser(brut) else {
            erreur = CarteRetrait.messageFormat
            return
        }
        envoi = true
        defer { envoi = false }
        do {
            resultat = try await modele.client!.verifierCarteRetrait(code)
            saisie = ""
            UIAccessibility.post(notification: .announcement, argument: CarteRetrait.libelleVerdict(resultat!.verdict))
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = "Pas de réseau : la carte n'est pas vérifiée."
        } catch {
            // Carte inconnue, expirée ou révoquée : message du serveur tel quel.
            erreur = error.localizedDescription
        }
    }
}
#endif
