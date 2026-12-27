#if os(iOS)
import ScolIACore
import SwiftUI

let ecranExamensCentre = EcranDeclare(.examensCentre) { EcranExamensCentre(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Centre d'examen (socle 38, EX16), miroir de `ExamensCentre.kt` : la chaîne de garde des sujets nationaux. Sessions de centre,
/// puis pour chaque épreuve la réception des sujets, l'ouverture des enveloppes et la remise des copies, chacune avec deux
/// témoins nommés. Chaque étape est un procès-verbal enregistré seulement après un geste explicite ; le serveur impose l'ordre
/// et juge les droits.
struct EcranExamensCentre: View {
    let modele: AppModele
    @State private var ouvert: String?

    var body: some View {
        if let id = ouvert {
            SuiviVue(modele: modele, id: id) { ouvert = nil }
        } else {
            ListeSessions(modele: modele) { ouvert = $0 }
        }
    }
}

private struct ListeSessions: View {
    let modele: AppModele
    let ouvrir: (String) -> Void

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "centre-sessions", charger: { direct(try await modele.client!.tableauBordExamens()) }) { t, _ in
                let l = ExamensCentre.sessionsCentre(t)
                Section("Centre d'examen") {
                    if l.isEmpty { Text("Aucune session de centre d'examen.") }
                    ForEach(l) { s in
                        VStack(alignment: .leading, spacing: 6) {
                            Ligne(titre: ExamensCentre.libelleSession(s), detail: s.problemes.map(ExamensCentre.libelleProbleme).joined(separator: ", "), droite: s.prete ? "Prête" : "À compléter")
                            Button("Suivre la chaîne des sujets") { ouvrir(s.sessionId) }
                                .frame(minHeight: 44)
                                .accessibilityIdentifier("centre-ouvrir-\(s.sessionId)")
                        }
                    }
                }
            }
            Text("La réception des listes de l'autorité, la purge et les registres se font sur le web.").font(Academie.police(.footnote))
        }
        .navigationTitle("Centre d'examen")
    }
}

private struct SuiviVue: View {
    let modele: AppModele
    let id: String
    let retour: () -> Void
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        List {
            Button("Retour aux sessions", action: retour)
                .frame(minHeight: 44)
                .accessibilityIdentifier("centre-retour")
            if let message { Text(message).accessibilityIdentifier("centre-message") }
            Chargeur(modele: modele, cle: "centre-\(id)-\(version)", charger: { direct(try await modele.client!.suiviCentreExamens(id)) }) { s, _ in
                Section(s.titre) {
                    Text("Du \(ExamensCentre.jour(s.du)) au \(ExamensCentre.jour(s.au)) · \(s.candidatsExterieurs) candidat(s) extérieur(s) · \(s.surveillantsConvoques) surveillant(s) convoqué(s)")
                    if s.purgee { Text("Session purgée : consultation seule.").foregroundStyle(.red) }
                    if s.epreuves.isEmpty { Text("Aucune épreuve dans cette session.") }
                }
                ForEach(s.epreuves) { e in
                    EpreuveVue(modele: modele, purgee: s.purgee, e: e) {
                        message = "Procès-verbal enregistré."
                        version += 1
                    }
                }
            }
        }
        .navigationTitle("Suivi de la chaîne")
    }
}

private struct EpreuveVue: View {
    let modele: AppModele
    let purgee: Bool
    let e: ChaineEpreuveCentre
    let termine: () -> Void
    @State private var action: ActionPv?

    var body: some View {
        Section {
            VStack(alignment: .leading, spacing: 4) {
                Text(e.libelle).font(Academie.police(.headline))
                Text("Début : \(ExamensCentre.quand(e.debut)) · \(ExamensCentre.libelleEtape(e.etape))")
                ForEach(ExamensCentre.traces(e), id: \.self) { Text($0).font(Academie.police(.subheadline)) }
            }
            .accessibilityIdentifier("centre-epreuve-\(e.epreuveId)")
            .sheet(item: $action) { a in
                PvVue(modele: modele, action: a.id, e: e) { ok in action = nil; if ok { termine() } }
            }
            if let prochaine = ExamensCentre.prochaineAction(e), !purgee {
                Button(ExamensCentre.libelleAction(prochaine)) { action = ActionPv(id: prochaine) }
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("centre-action-\(e.epreuveId)")
            }
        }
    }
}

private struct ActionPv: Identifiable { let id: String }

private struct PvVue: View {
    let modele: AppModele
    let action: String
    let e: ChaineEpreuveCentre
    /// `true` si le procès-verbal est enregistré, `false` si on annule.
    let fin: (Bool) -> Void
    @State private var jour: String
    @State private var heure: String
    @State private var coffre = ""
    @State private var intacts: Bool?
    @State private var observation = ""
    @State private var copies = ""
    @State private var remisA = ""
    @State private var recherche = ""
    @State private var candidats: [TemoinPossible] = []
    @State private var temoins: [TemoinPossible] = []
    @State private var envoi = false
    @State private var erreur: String?

    init(modele: AppModele, action: String, e: ChaineEpreuveCentre, fin: @escaping (Bool) -> Void) {
        self.modele = modele; self.action = action; self.e = e; self.fin = fin
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "Europe/Paris") ?? .current
        let p = cal.dateComponents([.year, .month, .day, .hour, .minute], from: Date())
        _jour = State(initialValue: String(format: "%04d-%02d-%02d", p.year ?? 1970, p.month ?? 1, p.day ?? 1))
        _heure = State(initialValue: String(format: "%02d:%02d", p.hour ?? 0, p.minute ?? 0))
    }

    private var instant: String? { ExamensCentre.instant(jour: jour, heure: heure) }
    private var avecTemoins: Bool { action != "bordereau" }

    private var pret: Bool {
        switch action {
        case "reception": return ExamensCentre.corpsReception(instant: instant, coffre: coffre, temoins: temoins) != nil
        case "ouverture": return intacts.flatMap { ExamensCentre.corpsOuverture(instant: instant, scellesIntacts: $0, observation: observation, temoins: temoins) } != nil
        default: return ExamensCentre.corpsBordereau(instant: instant, copies: copies, remisA: remisA) != nil
        }
    }

    var body: some View {
        NavigationStack {
            Form {
                Section { Text(e.libelle).font(Academie.police(.footnote)) }
                if let erreur { Text(erreur).foregroundStyle(.red) }
                Section("Date et heure (Paris)") {
                    TextField("Jour (AAAA-MM-JJ)", text: $jour).accessibilityIdentifier("centre-jour")
                    TextField("Heure (HH:MM)", text: $heure).accessibilityIdentifier("centre-heure")
                    if instant == nil { Text("Jour ou heure invalide.").foregroundStyle(.red) }
                }
                switch action {
                case "reception":
                    Section("Coffre ou lieu de dépôt") {
                        TextField("Coffre", text: $coffre).accessibilityIdentifier("centre-coffre")
                    }
                case "ouverture":
                    Section("Scellés") {
                        Picker("Scellés", selection: $intacts) {
                            Text("À préciser").tag(Bool?.none)
                            Text("Intacts").tag(Bool?.some(true))
                            Text("Non intacts").tag(Bool?.some(false))
                        }
                        TextField(intacts == false ? "Observation (obligatoire)" : "Observation (facultative)", text: $observation, axis: .vertical)
                            .accessibilityIdentifier("centre-observation")
                    }
                default:
                    Section("Copies") {
                        TextField("Nombre de copies", text: $copies).keyboardType(.numberPad).accessibilityIdentifier("centre-copies")
                        TextField("Remises à", text: $remisA).accessibilityIdentifier("centre-remis-a")
                    }
                }
                if avecTemoins {
                    Section("Deux témoins, personnes distinctes (\(temoins.count) / 2)") {
                        ForEach(temoins) { t in
                            Button("✓ \(t.label)") { temoins = ExamensCentre.basculerTemoin(temoins, t) }
                        }
                        TextField("Chercher un témoin", text: $recherche).accessibilityIdentifier("centre-recherche")
                        ForEach(candidats.filter { c in !temoins.contains { $0.userId == c.userId } }.prefix(8)) { t in
                            Button(t.role.isEmpty ? t.label : "\(t.label) · \(t.role)") { temoins = ExamensCentre.basculerTemoin(temoins, t) }
                        }
                    }
                }
                Section { Text("Ce procès-verbal engage le centre : il ne se modifie pas après enregistrement.").font(Academie.police(.footnote)) }
            }
            .navigationTitle(ExamensCentre.libelleAction(action))
            .task(id: recherche) { await chercher() }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fin(false) }.disabled(envoi) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Enregistrer") { Task { await envoyer() } }
                        .disabled(!pret || envoi)
                        .accessibilityIdentifier("centre-enregistrer")
                }
            }
        }
    }

    private func chercher() async {
        let r = ExamensCentre.recherche(recherche)
        guard avecTemoins, r.count >= 2 else { candidats = []; return }
        do { candidats = try await modele.client!.temoinsPossibles(r) } catch { candidats = [] }
    }

    private func envoyer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let c = modele.client!
            let intention = ExamensCentre.intention(action, e.epreuveId)
            switch action {
            case "reception":
                guard let corps = ExamensCentre.corpsReception(instant: instant, coffre: coffre, temoins: temoins) else { return }
                _ = try await modele.cles.executer(intention) { k in try await c.recevoirSujetsCentre(e.epreuveId, corps, cle: k) }
            case "ouverture":
                guard let i = intacts, let corps = ExamensCentre.corpsOuverture(instant: instant, scellesIntacts: i, observation: observation, temoins: temoins) else { return }
                _ = try await modele.cles.executer(intention) { k in try await c.ouvrirEnveloppesCentre(e.epreuveId, corps, cle: k) }
            default:
                guard let corps = ExamensCentre.corpsBordereau(instant: instant, copies: copies, remisA: remisA) else { return }
                _ = try await modele.cles.executer(intention) { k in try await c.remettreCopiesCentre(e.epreuveId, corps, cle: k) }
            }
            fin(true)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch is CancellationError {
            return
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
