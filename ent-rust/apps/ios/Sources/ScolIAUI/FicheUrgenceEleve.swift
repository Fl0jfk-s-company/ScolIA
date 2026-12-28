#if os(iOS)
import ScolIACore
import SwiftUI

// Socle 34 : fiche d'urgence d'un élève. La fiche n'est gardée qu'à l'écran et disparaît en le quittant.

let ecranFicheUrgence = EcranDeclare(.ficheUrgence) { EcranFicheUrgence(modele: $0.modele) }

struct EcranFicheUrgence: View {
    let modele: AppModele
    @State private var eleve: EleveCherche?
    @State private var motif: String?
    @State private var fiche: FicheUrgenceVue?
    @State private var erreur: String?
    @State private var envoi = false
    @Environment(\.openURL) private var ouvrirAdresse

    var body: some View {
        List {
            Section {
                Text(FicheUrgenceEleve.avertissement).font(.footnote)
                Button("Appeler le 15") { appeler("15") }
            }
            if let f = fiche {
                contenu(f)
            } else {
                Section("Élève") { ChoixEleve(modele: modele, eleve: $eleve, prefixe: "urgence") }
                Section {
                    Picker("Motif", selection: $motif) {
                        Text("Choisir").tag(String?.none)
                        ForEach(FicheUrgenceEleve.motifs, id: \.0) { code, libelle in Text(libelle).tag(String?.some(code)) }
                    }
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Ouvrir la fiche") { Task { await ouvrir() } }.disabled(envoi || eleve == nil || motif == nil)
                }
            }
        }
        .navigationTitle("Fiche d'urgence")
        .masqueSiCapture()
        .onDisappear { fiche = nil }
    }

    @ViewBuilder
    private func contenu(_ f: FicheUrgenceVue) -> some View {
        Section {
            Text(["\(f.prenom) \(f.nom)", f.classe].compactMap { $0 }.joined(separator: " · ")).font(.title2).accessibilityIdentifier("urgence-fiche")
            if let n = f.dateNaissance { Text("Né(e) le \(n)") }
            ForEach(Array(f.contraintes.enumerated()), id: \.offset) { _, c in Text(c.libelle).font(.headline).foregroundStyle(.red) }
            if f.trousseUrgence { Text("Trousse d'urgence : \(f.trousseLieu)") }
            Text(f.consigneGenerale)
            if let p = f.protocoleUrgence { Text("Protocole : \(p)") }
            if let t = f.urgenceTel { Button("\(f.medecinNom ?? "Médecin") : \(t)") { appeler(t) } }
        }
        personnes("Responsables", f.responsables)
        personnes("Contacts", f.contacts)
        Button("Fermer la fiche") { fiche = nil; eleve = nil; motif = nil }
    }

    @ViewBuilder
    private func personnes(_ titre: String, _ liste: [PersonneAPrevenir]) -> some View {
        if !liste.isEmpty {
            Section(titre) {
                ForEach(Array(liste.enumerated()), id: \.offset) { _, p in
                    VStack(alignment: .leading) {
                        Text("\(p.nom) · \(p.relation)\(p.peutRecuperer ? " · peut le ou la récupérer" : "")")
                        ForEach([p.telephone, p.telephone2].compactMap { $0 }, id: \.self) { tel in
                            Button(tel) { appeler(tel) }.buttonStyle(.borderless)
                        }
                    }
                }
            }
        }
    }

    private func appeler(_ numero: String) {
        guard let n = FicheUrgenceEleve.composable(numero), let url = URL(string: "tel:\(n)") else { return }
        ouvrirAdresse(url)
    }

    @MainActor
    private func ouvrir() async {
        guard let e = eleve, let m = motif else { return }
        envoi = true
        defer { envoi = false }
        erreur = await executerGeste(modele, coupure: FicheUrgenceEleve.messageCoupure) {
            fiche = try await modele.client!.ouvrirFicheUrgence(e.id, motif: m)
        }
    }
}
#endif
