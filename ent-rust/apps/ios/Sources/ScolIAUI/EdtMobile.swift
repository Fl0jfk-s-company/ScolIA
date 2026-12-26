#if os(iOS)
import ScolIACore
import SwiftUI

let ecranEdtDemain = EcranDeclare(.edtDemain) { EcranDemain(modele: $0.modele) }
let ecranEdtDemandes = EcranDeclare(.edtDemandes) { EcranDemandesEdt(modele: $0.modele, moi: $0.me.userId) }

private func frais<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func jourDeLAppareil() -> String {
    let f = DateFormatter()
    f.calendar = Calendar(identifier: .iso8601)
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date())
}

/// Semaine avec ses changements, miroir de `MaSemaine`. `eleveId` nul : la sienne (personnel).
struct MaSemaine: View {
    let modele: AppModele
    let moi: String
    var eleveId: String?
    @State private var decalage = 0

    var body: some View {
        let lundi = EdtMobile.lundi(jourDeLAppareil(), decalage: decalage)
        List {
            if let id = eleveId { ChangementsEdtSection(modele: modele, eleveId: id) }
            HStack {
                Button("Précédente") { decalage -= 1 }.accessibilityIdentifier("semaine-avant")
                Button("Cette semaine") { decalage = 0 }.disabled(decalage == 0)
                Button("Suivante") { decalage += 1 }.accessibilityIdentifier("semaine-apres")
            }
            // Sans style explicite, une ligne de liste déclenche tous ses boutons à la fois.
            .buttonStyle(.bordered)
            Chargeur(modele: modele, cle: "semaine-\(eleveId ?? "moi")-\(lundi)", charger: { try await charger(lundi) }) { v, _ in
                semaine(v.0, v.1)
            }
        }
    }

    private func charger(_ lundi: String) async throws -> Lecture<(SemaineEdt, [ChangementEdt])> {
        let l = try await modele.lecteur!.lire(EdtMobile.cheminSemaine(lundi, eleveId: eleveId), SemaineEdt.self)
        var changements: [ChangementEdt] = []
        // Les changements ne servent qu'à signaler une salle changée : leur échec ne masque pas la semaine.
        if let id = eleveId, !l.horsLigne {
            do {
                changements = try await modele.client!.changementsEdt(eleveId: id, du: lundi, au: EdtMobile.ajouter(lundi, 6))
            } catch ErreurApi.nonAuthentifie {
                throw ErreurApi.nonAuthentifie
            } catch is ErreurApi {
            }
        }
        return Lecture(valeur: (l.valeur, changements), horsLigne: l.horsLigne, horodatage: l.horodatage)
    }

    @ViewBuilder
    private func semaine(_ s: SemaineEdt, _ changements: [ChangementEdt]) -> some View {
        Text("Semaine du \(AgendaMobile.titreJour(s.lundi))" + (s.semaineAb.map { " (semaine \($0))" } ?? ""))
            .font(.headline)
        let jours = EdtMobile.jours(s)
        if jours.isEmpty { Text("Aucun cours cette semaine.").accessibilityIdentifier("semaine-vide") }
        ForEach(jours, id: \.self) { j in
            Section(AgendaMobile.titreJour(j)) {
                if let f = s.joursFermes.first(where: { $0.jour == j }) { Text("Établissement fermé : \(f.libelle)") }
                ForEach(Array(EdtMobile.seancesDu(s, j).enumerated()), id: \.offset) { _, x in
                    Ligne(titre: EdtMobile.titreSeance(x),
                          detail: [EdtMobile.changement(x, moi: moi, changements: changements),
                                   EdtMobile.detailSeance(x, personnel: eleveId == nil)]
                            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · "))
                        .strikethrough(EdtMobile.sansCours(x))
                }
            }
        }
    }
}

struct EcranDemain: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "edt-demain", charger: { frais(try await modele.client!.edtDemain()) }) { t, _ in
                Section(AgendaMobile.titreJour(t.jour)) {
                    Ligne(titre: "Intervenants absents", droite: "\(t.intervenantsAbsents.count)")
                    Ligne(titre: "Remplacements à faire", droite: "\(t.remplacementsAFaire)")
                    Ligne(titre: "Remplacements faits", droite: "\(t.remplacementsFaits)")
                    Ligne(titre: "Salles fermées", droite: "\(t.sallesFermees.count)")
                    Ligne(titre: "Séances à déplacer (salles fermées)",
                          droite: "\(t.sallesFermees.reduce(0) { $0 + $1.nbSeancesADeplacer })")
                    Ligne(titre: "Changements", detail: EdtMobile.resumeChangements(t.changements))
                }
                Section("Séances non assurées") {
                    if t.seancesNonAssurees.isEmpty { Text("Aucune.") }
                    ForEach(Array(t.seancesNonAssurees.enumerated()), id: \.offset) { _, s in
                        Ligne(titre: "\(s.heureDebut.prefix(5))–\(s.heureFin.prefix(5)) · \(s.classe)",
                              detail: EdtMobile.raisonNonAssuree(s.raison))
                    }
                }
                Section("Permanence attendue") {
                    if t.permanences.isEmpty { Text("Aucune.") }
                    ForEach(Array(t.permanences.enumerated()), id: \.offset) { _, p in
                        Ligne(titre: "\(p.heureDebut.prefix(5))–\(p.heureFin.prefix(5))", droite: "\(p.effectif) élève(s)")
                    }
                }
            }
        }
        .navigationTitle("Demain")
    }
}

private struct Geste: Identifiable {
    let demande: EdtDemande
    let type: String
    var id: String { demande.id + type }
    var decision: Bool { type == "accepter" || type == "refuser" }
    var question: String {
        switch type {
        case "annuler": return "Annuler cette demande ?"
        case "echange-oui": return "Accepter cet échange ?"
        case "echange-non": return "Refuser cet échange ?"
        case "accepter": return "Accepter la demande ?"
        default: return "Refuser la demande ?"
        }
    }
}

struct EcranDemandesEdt: View {
    let modele: AppModele
    let moi: String
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?
    @State private var info: String?
    @State private var geste: Geste?
    @State private var motif = ""

    var body: some View {
        List {
            if let info { Text(info).accessibilityIdentifier("edt-demande-info") }
            if let erreur { Text(erreur).foregroundStyle(.red) }
            // Les sections suivent les droits du compte ; le serveur reste juge de chaque geste.
            Chargeur(modele: modele, cle: "edt-droits", charger: { frais(try await modele.client!.mesDroits()) }) { droits, _ in
                if droits.contains(where: { $0.action == EdtMobile.droitFaire }) { mesDemandes }
                if droits.contains(where: { $0.action == EdtMobile.droitTraiter }) { file }
            }
        }
        .navigationTitle("Demandes d'emploi du temps")
        .sheet(item: $geste) { g in confirmation(g) }
    }

    private var mesDemandes: some View {
        Section("Mes demandes") {
            Chargeur(modele: modele, cle: "mes-\(version)", charger: { frais(try await modele.client!.demandesEdt()) }) { l, _ in
                if l.isEmpty { Text("Aucune demande. Le dépôt se fait sur le web.") }
                ForEach(EdtMobile.trier(l, moi: moi)) { d in
                    VStack(alignment: .leading, spacing: 6) {
                        Ligne(titre: "\(EdtMobile.nature(d.nature)) · \(EdtMobile.etat(d))",
                              detail: [EdtMobile.origine(d, moi: moi), EdtMobile.detail(d)].filter { !$0.isEmpty }.joined(separator: " · "))
                        HStack {
                            if EdtMobile.aRepondre(d, moi: moi) {
                                bouton("Accepter", d, "echange-oui")
                                bouton("Refuser", d, "echange-non")
                            }
                            if EdtMobile.annulable(d, moi: moi) { bouton("Annuler ma demande", d, "annuler") }
                        }
                        .buttonStyle(.bordered)
                    }
                }
            }
        }
    }

    private var file: some View {
        Section("À décider") {
            Chargeur(modele: modele, cle: "file-\(version)", charger: { frais(try await modele.client!.fileDemandesEdt()) }) { l, _ in
                if l.isEmpty { Text("Aucune demande en attente.") }
                ForEach(l) { d in
                    VStack(alignment: .leading, spacing: 6) {
                        Ligne(titre: EdtMobile.nature(d.nature), detail: EdtMobile.detail(d))
                        if EdtMobile.decidable(d, moi: moi) {
                            HStack {
                                bouton("Accepter", d, "accepter")
                                bouton("Refuser", d, "refuser")
                            }
                            .buttonStyle(.bordered)
                        }
                    }
                }
            }
        }
    }

    private func bouton(_ libelle: String, _ d: EdtDemande, _ type: String) -> some View {
        Button(libelle) {
            motif = ""
            geste = Geste(demande: d, type: type)
        }
        .disabled(envoi)
        .accessibilityIdentifier("edt-\(type)-\(d.id)")
    }

    private func confirmation(_ g: Geste) -> some View {
        NavigationStack {
            Form {
                Text("\(EdtMobile.nature(g.demande.nature)). \(EdtMobile.detail(g.demande))")
                if g.type == "accepter" { Text("L'emploi du temps sera modifié.") }
                if g.decision {
                    TextField(g.type == "refuser" ? "Motif (obligatoire)" : "Motif (facultatif)", text: $motif, axis: .vertical)
                        .accessibilityIdentifier("edt-motif")
                }
            }
            .navigationTitle(g.question)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Retour") { geste = nil }.disabled(envoi) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Confirmer") { envoyer(g) }
                        .disabled(envoi || (g.decision && !EdtMobile.decisionValide(accepte: g.type == "accepter", motif: motif)))
                        .accessibilityIdentifier("edt-confirmer")
                }
            }
        }
        .presentationDetents([.medium])
    }

    private func envoyer(_ g: Geste) {
        let id = g.demande.id
        let m = motif
        envoi = true
        erreur = nil
        info = nil
        Task {
            do {
                let client = modele.client!
                info = try await modele.cles.executer("edt-demande:\(id):\(g.type):\(m.trimmingCharacters(in: .whitespacesAndNewlines))") { k -> String in
                    switch g.type {
                    case "annuler":
                        _ = try await client.annulerDemandeEdt(id, cle: k)
                        return "Demande annulée."
                    case "echange-oui":
                        _ = try await client.repondreEchangeEdt(id, accepte: true, cle: k)
                        return "Échange accepté : il attend la décision."
                    case "echange-non":
                        _ = try await client.repondreEchangeEdt(id, accepte: false, cle: k)
                        return "Échange refusé."
                    default:
                        let r = try await client.deciderDemandeEdt(id, accepte: g.type == "accepter", motif: m, cle: k)
                        return EdtMobile.messageDecision(r)
                    }
                }
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let message) {
                modele.miseAJourRequise = message
            } catch {
                erreur = error.localizedDescription
            }
            envoi = false
            geste = nil
            version += 1
        }
    }
}
#endif
