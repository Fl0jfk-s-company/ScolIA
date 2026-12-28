#if os(iOS)
import ScolIACore
import SwiftUI

// Socle 34 : déclarer un accident d'élève sur le vif. Rien n'est gardé sur le téléphone.

let ecranAccidentEleve = EcranDeclare(.accidentEleve) { EcranAccidentEleve(modele: $0.modele) }

struct EcranAccidentEleve: View {
    let modele: AppModele
    @State private var eleve: EleveCherche?
    @State private var saisie = ""
    @State private var terme = ""
    @State private var jour = AccidentEleve.jour(Date())
    @State private var heure = AccidentEleve.heure(Date())
    @State private var lieu = ""
    @State private var circonstances = ""
    @State private var soins: Set<String> = []
    @State private var temoins = ""
    @State private var suite = "a_preciser"
    @State private var complement = ""
    @State private var erreur: String?
    @State private var envoye = false
    @State private var dejaRecue = false
    @State private var confirmer = false
    @State private var envoi = false

    var body: some View {
        List {
            Section { Text(AccidentEleve.rappel).font(.footnote) }
            if envoye {
                Text(dejaRecue ? AccidentEleve.dejaRecue : AccidentEleve.envoye).font(.headline).accessibilityIdentifier("accident-envoye")
                Text(AccidentEleve.surLeWeb)
                Button("Déclarer un autre accident") { envoye = false }
            } else {
                formulaire
            }
        }
        .navigationTitle("Déclarer un accident")
        .masqueSiCapture()
        .confirmationDialog("Enregistrer cet accident ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") { Task { await envoyer() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("\(eleve.map(AccidentEleve.nomComplet) ?? ""), le \(jour) à \(heure).")
        }
    }

    @ViewBuilder
    private var formulaire: some View {
        Section("Élève") {
            if let e = eleve {
                Text(AccidentEleve.nomComplet(e)).font(.headline)
                Button("Changer") { eleve = nil }
            } else {
                TextField("Nom de l'élève", text: $saisie).autocorrectionDisabled().onSubmit { terme = saisie }
                Button("Chercher") { terme = saisie }.disabled(saisie.trimmingCharacters(in: .whitespaces).count < 2)
                if !terme.isEmpty {
                    Chargeur(modele: modele, cle: "accident-eleves#\(terme)", charger: {
                        Lecture(valeur: try await modele.client!.chercherEleves(terme), horsLigne: false, horodatage: Date())
                    }) { liste, _ in
                        if liste.isEmpty { Text("Aucun élève trouvé.") }
                        ForEach(liste.prefix(20)) { e in
                            Button(AccidentEleve.nomComplet(e)) { eleve = e }
                        }
                    }
                }
            }
        }
        Section("Où et quand") {
            TextField("Date (JJ/MM/AAAA)", text: $jour)
            TextField("Heure (HH:MM)", text: $heure)
            TextField("Lieu", text: $lieu)
            TextField("Circonstances (les faits)", text: $circonstances, axis: .vertical).lineLimit(3...8)
        }
        Section("Premiers soins") {
            ForEach(AccidentEleve.soins, id: \.0) { code, libelle in
                Toggle(libelle, isOn: Binding(get: { soins.contains(code) }, set: { if $0 { soins.insert(code) } else { soins.remove(code) } }))
            }
        }
        Section("Suites") {
            Picker("Suites", selection: $suite) {
                ForEach(AccidentEleve.suites, id: \.0) { code, libelle in Text(libelle).tag(code) }
            }
            TextField("Témoins (facultatif)", text: $temoins, axis: .vertical)
            TextField("Complément (famille prévenue, etc.)", text: $complement, axis: .vertical)
        }
        Section {
            if let e = erreur { MessageErreur(texte: e) }
            Button("Enregistrer au registre") {
                erreur = AccidentEleve.erreur(eleveId: eleve?.id, jour: jour, heure: heure, lieu: lieu, circonstances: circonstances, temoins: temoins, complement: complement, maintenant: Date())
                if erreur == nil { confirmer = true }
            }
            .disabled(envoi)
        }
    }

    private func vider() {
        eleve = nil; saisie = ""; terme = ""; lieu = ""; circonstances = ""; soins = []; temoins = ""; suite = "a_preciser"; complement = ""
        erreur = nil; jour = AccidentEleve.jour(Date()); heure = AccidentEleve.heure(Date())
    }

    @MainActor
    private func envoyer() async {
        guard let e = eleve, let quand = AccidentEleve.instant(jour, heure) else { return }
        let nettoyer: (String) -> String = { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
        let corps = SaisieAccident(eleveId: e.id, survenuLe: quand, lieu: nettoyer(lieu), circonstances: nettoyer(circonstances),
                                   soins: AccidentEleve.soins.map(\.0).filter { soins.contains($0) }, temoins: nettoyer(temoins),
                                   suite: suite, complement: nettoyer(complement))
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            dejaRecue = try await modele.cles.executer(AccidentEleve.intention(corps)) { (k: String) in try await modele.client!.declarerAccident(corps, cle: k) }
            vider()
            envoye = true
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = AccidentEleve.messageCoupure
        } catch is CancellationError {
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
