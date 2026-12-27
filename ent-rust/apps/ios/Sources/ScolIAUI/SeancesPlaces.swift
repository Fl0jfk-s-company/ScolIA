#if os(iOS)
import ScolIACore
import SwiftUI

let ecranSeancesPlaces = EcranDeclare(.seancesPlaces) { EcranSeancesPlaces(modele: $0.modele) }

/// Séances à places (socle 19, AG6), miroir de `SeancesPlaces.kt`. Lecture directe ; inscrire et désinscrire sont confirmés.
struct EcranSeancesPlaces: View {
    let modele: AppModele
    @State private var version = 0

    var body: some View {
        Form {
            Button("Actualiser") { version += 1 }
            Chargeur(modele: modele, cle: "seances-\(version)", charger: {
                Lecture(valeur: try await modele.client!.seancesPlaces().sessions, horsLigne: false, horodatage: Date())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune séance proposée.") }
                ForEach(liste) { s in
                    NavigationLink {
                        DetailSeance(modele: modele, id: s.id)
                    } label: {
                        VStack(alignment: .leading) {
                            Text(s.titre).bold()
                            if let j = s.prochainJour { Text(SeancesPlaces.jour(j)) }
                            if s.statut == "annulee" { Text("Annulée").font(.subheadline) }
                        }
                    }
                }
            }
        }
        .navigationTitle("Inscriptions aux séances")
        .masqueSiCapture()
    }
}

/// Geste en attente de confirmation : ce qui est demandé (élève, créneau) et l'action.
private struct Geste {
    enum Action {
        case inscrire(creneau: String, demande: DemandeInscriptionSeance)
        case desinscrire(String)
    }
    let titre: String
    let detail: String
    let bouton: String
    let action: Action
}

private struct DetailSeance: View {
    let modele: AppModele
    let id: String
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?
    @State private var geste: Geste?
    @State private var eleve: String?
    @State private var accompagnants = 0

    var body: some View {
        Form {
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "seance-\(id)-\(version)", charger: {
                Lecture(valeur: try await modele.client!.seancePlaces(id), horsLigne: false, horodatage: Date())
            }) { d, _ in
                let choisi = eleve ?? (d.eleves.count == 1 ? d.eleves.first?.eleveId : nil)
                Section(d.titre) {
                    if let t = d.description { Text(t) }
                    if let l = d.limiteLe { Text("Inscriptions jusqu'au \(SeancesPlaces.jour(l))") }
                    if d.statut == "annulee" { Text("Annulée" + (d.motifAnnulation.map { " : \($0)" } ?? "")) }
                    if d.eleves.count > 1 {
                        Picker("Élève", selection: $eleve) {
                            Text("Choisir").tag(String?.none)
                            ForEach(d.eleves, id: \.eleveId) { e in Text(e.nom).tag(String?.some(e.eleveId)) }
                        }
                    }
                    if d.jePeuxInscrire && d.accompagnantsMax > 0 {
                        Stepper("Accompagnants : \(accompagnants)", value: $accompagnants, in: 0...d.accompagnantsMax)
                    }
                }
                ForEach(d.creneaux) { c in
                    Section(SeancesPlaces.quand(c)) {
                        if let l = c.lieu { Text("Lieu : \(l)") }
                        Text(c.annule ? "Créneau annulé" + (c.motifAnnulation.map { " : \($0)" } ?? "") : SeancesPlaces.places(c))
                        ForEach(d.inscriptions.filter { $0.creneauId == c.id }) { i in
                            Text("\(i.eleveNom) : \(SeancesPlaces.libelleStatut(i.statut))")
                            if SeancesPlaces.peutDesinscrire(d, i) {
                                Button("Désinscrire \(i.eleveNom)") {
                                    geste = Geste(titre: "Désinscrire \(i.eleveNom) ?",
                                                  detail: "Créneau du \(SeancesPlaces.quand(c))",
                                                  bouton: "Désinscrire",
                                                  action: .desinscrire(i.id))
                                }
                                .disabled(envoi)
                            }
                        }
                        if let e = choisi, SeancesPlaces.peutInscrire(d, c, eleveId: e) {
                            Button("Inscrire") {
                                let nom = d.eleves.first { $0.eleveId == e }?.nom ?? "l'élève"
                                let plus = accompagnants > 0 ? ", accompagnants : \(accompagnants)" : ""
                                geste = Geste(titre: "Inscrire \(nom) ?",
                                              detail: "Créneau du \(SeancesPlaces.quand(c))\(plus)",
                                              bouton: "Inscrire",
                                              action: .inscrire(creneau: c.id, demande: DemandeInscriptionSeance(eleveId: e, accompagnants: accompagnants)))
                            }
                            .disabled(envoi)
                        }
                    }
                }
            }
        }
        .navigationTitle("Séance")
        .masqueSiCapture()
        .confirmationDialog(geste?.titre ?? "", isPresented: Binding(get: { geste != nil }, set: { if !$0 { geste = nil } }),
                            titleVisibility: .visible, presenting: geste) { g in
            Button(g.bouton) { executer(g) }
            Button("Retour", role: .cancel) {}
        } message: { g in
            Text(g.detail)
        }
    }

    private func executer(_ g: Geste) {
        geste = nil
        Task { @MainActor in
            envoi = true
            erreur = nil
            defer { envoi = false }
            do {
                switch g.action {
                case let .inscrire(creneau, demande):
                    let famille = "seance-inscrire:\(creneau):\(demande.eleveId):"
                    try await modele.cles.executer("\(famille)\(demande.accompagnants)", famille: famille) { (k: String) in
                        try await modele.client!.inscrireSeance(creneau, demande, cle: k)
                    }
                case let .desinscrire(inscription):
                    try await modele.cles.executer("seance-desinscrire:\(inscription)") { (k: String) in
                        try await modele.client!.desinscrireSeance(inscription, cle: k)
                    }
                }
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : la demande n'est peut-être pas passée. Actualisez avant de recommencer."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
