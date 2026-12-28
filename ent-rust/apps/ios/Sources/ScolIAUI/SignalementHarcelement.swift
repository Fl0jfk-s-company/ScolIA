#if os(iOS)
import ScolIACore
import SwiftUI

// Socle 13 : signaler un harcèlement. Rien n'est gardé sur le téléphone.

let ecranSignalementHarcelement = EcranDeclare(.signalementHarcelement) { EcranSignalementHarcelement(modele: $0.modele, personnel: $0.espace.profil == .personnel) }

struct EcranSignalementHarcelement: View {
    let modele: AppModele
    let personnel: Bool
    @State private var nature: String?
    @State private var cadre: String?
    @State private var recit = ""
    @State private var eleve: EleveCherche?
    @State private var anonyme = false
    @State private var temoin = false
    @State private var erreur: String?
    @State private var accuse: AccuseSignalement?
    @State private var confirmer = false
    @State private var envoi = false
    @State private var version = 0

    var body: some View {
        List {
            Section { Text(SignalementHarcelement.urgence).font(.footnote) }
            if let a = accuse {
                Text("\(a.numero) : \(a.texte)").font(.headline).accessibilityIdentifier("harcelement-accuse")
                Button("Faire un autre signalement") { accuse = nil }
            } else {
                formulaire
            }
            Chargeur(modele: modele, cle: "harcelement-miens#\(version)", charger: {
                Lecture(valeur: try await modele.client!.mesSignalementsHarcelement(), horsLigne: false, horodatage: Date())
            }) { liste, _ in
                if !liste.isEmpty { Text("Mes signalements").font(.headline) }
                ForEach(liste) { s in
                    Text("\(s.numero) · \(SignalementHarcelement.libelleNature(s.nature)) · reçu le \(String(s.recuLe.prefix(10)))")
                }
            }
        }
        .navigationTitle("Signaler un harcèlement")
        .masqueSiCapture()
        .confirmationDialog("Envoyer ce signalement ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { Task { await envoyer() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Il est transmis aux personnes chargées de le traiter.")
        }
    }

    @ViewBuilder
    private var formulaire: some View {
        Section("De quoi s'agit-il ?") {
            Picker("Nature", selection: $nature) {
                Text("Choisir").tag(String?.none)
                ForEach(SignalementHarcelement.natures, id: \.0) { code, libelle in Text(libelle).tag(String?.some(code)) }
            }
            Picker("Où cela se passe-t-il ?", selection: $cadre) {
                Text("Choisir").tag(String?.none)
                ForEach(SignalementHarcelement.cadres, id: \.0) { code, libelle in Text(libelle).tag(String?.some(code)) }
            }
            TextField("Les faits", text: $recit, axis: .vertical).lineLimit(4...10)
        }
        if personnel {
            Section("Élève concerné (facultatif)") { ChoixEleve(modele: modele, eleve: $eleve, prefixe: "harcelement") }
        }
        Section {
            Toggle("J'en suis témoin", isOn: $temoin)
            Toggle("Ne pas donner mon nom", isOn: $anonyme)
            if let e = erreur { MessageErreur(texte: e) }
            Button("Envoyer le signalement") {
                erreur = SignalementHarcelement.erreur(nature: nature, cadre: cadre, recit: recit)
                if erreur == nil { confirmer = true }
            }
            .disabled(envoi)
        }
    }

    @MainActor
    private func envoyer() async {
        guard let n = nature, let c = cadre else { return }
        let corps = SaisieSignalement(nature: n, cadre: c, recit: recit.trimmingCharacters(in: .whitespacesAndNewlines),
                                      eleveId: eleve?.id, anonyme: anonyme, temoin: temoin)
        envoi = true
        defer { envoi = false }
        var recu: AccuseSignalement?
        erreur = await executerGeste(modele, coupure: SignalementHarcelement.messageCoupure) {
            recu = try await modele.cles.executer(SignalementHarcelement.intention(corps)) { (k: String) in
                try await modele.client!.signalerHarcelement(corps, cle: k)
            }
        }
        guard let r = recu else { return }
        accuse = r
        nature = nil; cadre = nil; recit = ""; eleve = nil; anonyme = false; temoin = false
        version += 1
    }
}
#endif
