#if os(iOS)
import ScolIACore
import SwiftUI

// Inclusion (socle 35, IN4), écrans du module « Accompagnements AESH » pour la direction et le référent : liste des accompagnements,
// affectation, plages hebdomadaires, fin, synthèse notifié/planifié. L'AESH, lui, garde « Mes élèves » et ses notes (IN10a,
// `Inclusion.swift`). Santé indirecte : lecture à chaque ouverture auprès du serveur (jamais le cache hors ligne), aucun
// rafraîchissement automatique, contenu masqué pendant une recopie d'écran. Le serveur décide de tout.

let ecranInclusionAesh = EcranDeclare(.inclusionAesh) { EcranInclusionAesh(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// 403 et 404 : pas d'oracle d'existence, une liste vide.
private func lireOuVide<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

struct EcranInclusionAesh: View {
    let modele: AppModele
    @State private var clos = false
    @State private var version = 0

    var body: some View {
        List {
            Section {
                NavigationLink("Affecter un accompagnant") { EcranAffectation(modele: modele) }
                NavigationLink("Notifié et planifié, par élève") { EcranSyntheseAesh(modele: modele) }
                NavigationLink("Mes élèves accompagnés") { EcranMesAccompagnes(modele: modele) }
            }
            Section {
                Toggle("Afficher aussi les accompagnements terminés", isOn: $clos)
            }
            Section("Accompagnements") {
                Chargeur(modele: modele, cle: "inclusion-accompagnements-\(clos)#\(version)", charger: {
                    direct(try await lireOuVide([AccompagnementVue]()) { try await modele.client!.inclusionAccompagnements(clos: clos) })
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun accompagnement.") }
                    ForEach(liste) { a in
                        NavigationLink {
                            DetailAccompagnement(modele: modele, depart: a, apres: { version += 1 })
                        } label: {
                            Ligne(titre: InclusionAesh.titre(a), detail: InclusionAesh.detail(a, dateFr: dateFr), droite: a.enCours ? nil : "Terminé")
                        }
                    }
                }
            }
        }
        .navigationTitle("Accompagnements AESH")
        .masqueSiCapture()
    }
}

// MARK: - Détail : plages et fin

private struct DetailAccompagnement: View {
    let modele: AppModele
    let depart: AccompagnementVue
    let apres: () -> Void
    @State private var courant: AccompagnementVue?
    @State private var finir = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var terminee = false

    private var a: AccompagnementVue { courant ?? depart }

    var body: some View {
        List {
            Section {
                Text(InclusionAesh.detail(a, dateFr: dateFr))
                if let alerte = InclusionAesh.alerteCouverture(minutesNotifiees: a.minutesNotifiees, minutesPlanifiees: a.minutesPlanifiees) {
                    Text(alerte).font(.footnote).foregroundStyle(.secondary)
                }
                Text(Inclusion.libelleType(a.typeAccompagnement)).font(.footnote)
            }
            Section("Plages hebdomadaires") {
                if a.plages.isEmpty { Text("Aucune plage définie.") }
                ForEach(Array(InclusionAesh.triees(a.plages).enumerated()), id: \.offset) { _, p in
                    Ligne(titre: Inclusion.libellePlage(p), detail: InclusionAesh.libelleNature(p.nature))
                }
                if a.enCours && !terminee {
                    NavigationLink("Modifier les plages") {
                        EcranPlages(modele: modele, accompagnement: a, apres: { courant = $0; apres() })
                    }
                }
            }
            if terminee { Section { Text("L'accompagnement est terminé.").font(.headline) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if a.enCours && !terminee {
                Section {
                    Button("Terminer l'accompagnement", role: .destructive) { finir = true }
                        .buttonStyle(.borderless)
                        .disabled(envoi)
                        .accessibilityLabel("Terminer l'accompagnement de \(a.prenom) \(a.nom)")
                }
            }
        }
        .confirmationDialog("Terminer cet accompagnement ?", isPresented: $finir, titleVisibility: .visible) {
            ForEach(InclusionAesh.motifsFin, id: \.self) { motif in
                Button(InclusionAesh.libelleMotifFin(motif), role: .destructive) { terminer(motif) }
            }
        } message: {
            Text("Choisissez le motif. La fin est enregistrée à la date du jour et ne peut pas être annulée ici.")
        }
        .navigationTitle(InclusionAesh.titre(a))
        .masqueSiCapture()
    }

    private func terminer(_ motif: String) {
        let corps = FinAccompagnementBody(motif: motif)
        let id = a.id
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionAesh.messageCoupure) {
                try await modele.cles.executer(InclusionAesh.intentionFin(id, corps)) { (k: String) async throws -> Void in
                    try await modele.client!.inclusionTerminerAccompagnement(id, corps, cle: k)
                }
                terminee = true
                apres()
            }
        }
    }
}

/// Éditeur des plages : la liste enregistrée remplace entièrement l'ancienne. Un chevauchement avec un autre accompagnement de l'AESH
/// est enregistré et signalé (conflits), jamais bloquant.
private struct EcranPlages: View {
    let modele: AppModele
    let accompagnement: AccompagnementVue
    let apres: (AccompagnementVue) -> Void
    @State private var plages: [PlageAccompagnement] = []
    @State private var charge = false
    @State private var jour = 1
    @State private var nature = "cours"
    @State private var debut = EcranPlages.heure(8, 0)
    @State private var fin = EcranPlages.heure(9, 0)
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var conflits: [ConflitPlage] = []
    @State private var enregistre = false

    fileprivate static func heure(_ h: Int, _ m: Int) -> Date {
        Calendar.current.date(bySettingHour: h, minute: m, second: 0, of: Date()) ?? Date()
    }

    private func texte(_ d: Date) -> String {
        let c = Calendar.current.dateComponents([.hour, .minute], from: d)
        return InclusionAesh.heureServeur(heures: c.hour ?? 0, minutes: c.minute ?? 0)
    }

    private var plageSaisie: PlageAccompagnement {
        PlageAccompagnement(nature: nature, jourSemaine: jour, debut: texte(debut), fin: texte(fin))
    }

    private var erreurListe: String? { InclusionAesh.erreurPlages(plages) }

    var body: some View {
        List {
            Section("Plages actuelles") {
                if plages.isEmpty { Text("Aucune plage.") }
                ForEach(Array(InclusionAesh.triees(plages).enumerated()), id: \.offset) { _, p in
                    Ligne(titre: Inclusion.libellePlage(p), detail: InclusionAesh.libelleNature(p.nature))
                }
                .onDelete { positions in
                    let triees = InclusionAesh.triees(plages)
                    plages = triees.enumerated().filter { !positions.contains($0.offset) }.map(\.element)
                    enregistre = false
                }
            }
            Section("Ajouter une plage") {
                Picker("Jour", selection: $jour) {
                    ForEach(1...7, id: \.self) { Text(Inclusion.libelleJour($0).capitalized).tag($0) }
                }
                Picker("Moment", selection: $nature) {
                    ForEach(InclusionAesh.natures, id: \.self) { Text(InclusionAesh.libelleNature($0)).tag($0) }
                }
                DatePicker("Début", selection: $debut, displayedComponents: .hourAndMinute)
                DatePicker("Fin", selection: $fin, displayedComponents: .hourAndMinute)
                Button("Ajouter cette plage") {
                    let nouvelle = plageSaisie
                    if let e = InclusionAesh.erreurPlages([nouvelle]) { erreur = e; return }
                    erreur = nil
                    enregistre = false
                    plages.append(nouvelle)
                }
                .buttonStyle(.borderless)
            }
            if let e = erreur ?? erreurListe { Section { MessageErreur(texte: e) } }
            if enregistre {
                Section {
                    Text("Plages enregistrées.").font(.headline)
                    ForEach(Array(conflits.enumerated()), id: \.offset) { _, c in
                        Text(InclusionAesh.libelleConflit(c)).font(.footnote).foregroundStyle(.orange)
                    }
                }
            }
            Section {
                Button("Enregistrer les plages") { confirmer = true }
                    .buttonStyle(.borderless)
                    .disabled(envoi || erreurListe != nil)
            }
        }
        .confirmationDialog("Enregistrer ces plages ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") { enregistrer() }
        } message: {
            Text("Elles remplacent les plages actuelles de \(accompagnement.prenom) \(accompagnement.nom).")
        }
        .navigationTitle("Plages")
        .masqueSiCapture()
        .onAppear {
            if !charge { plages = accompagnement.plages; charge = true }
        }
    }

    private func enregistrer() {
        let corps = DefinirPlagesBody(plages: InclusionAesh.triees(plages))
        let id = accompagnement.id
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionAesh.messageCoupure) {
                let r = try await modele.cles.executer(InclusionAesh.intentionPlages(id, corps)) { (k: String) async throws -> PlagesDefinies in
                    try await modele.client!.inclusionDefinirPlages(id, corps, cle: k)
                }
                conflits = r.conflits
                plages = r.accompagnement.plages
                enregistre = true
                apres(r.accompagnement)
            }
        }
    }
}

// MARK: - Affectation

private struct EcranAffectation: View {
    let modele: AppModele
    @State private var termeEleve = ""
    @State private var eleves: [EleveLigne] = []
    @State private var eleve: EleveLigne?
    @State private var termeAgent = ""
    @State private var agents: [AgentResume] = []
    @State private var agent: AgentResume?
    @State private var type = "individuelle"
    @State private var minutes = ""
    @State private var temporaire = false
    @State private var debutPrecis = false
    @State private var du = Date()
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var recherche = false
    @State private var erreur: String?
    @State private var resultat: String?

    private var minutesSaisies: Int? { Int(Inclusion.net(minutes)) }

    private var erreurSaisie: String? {
        InclusionAesh.erreurAffectation(eleveId: eleve?.id, agentId: agent?.agentId, type: type, minutes: minutesSaisies)
    }

    private func jourChoisi() -> String? {
        guard debutPrecis else { return nil }
        let c = Calendar.current.dateComponents([.year, .month, .day], from: du)
        return InclusionAesh.jourServeur(annee: c.year ?? 1970, mois: c.month ?? 1, jour: c.day ?? 1)
    }

    var body: some View {
        List {
            if let r = resultat { Section { Text(r).font(.headline) } }
            Section("Élève") {
                if let e = eleve {
                    Ligne(titre: FicheEleve.nomComplet(e), detail: e.classe)
                    Button("Changer d'élève") { eleve = nil; eleves = [] }.buttonStyle(.borderless)
                } else {
                    TextField("Nom ou prénom de l'élève", text: $termeEleve)
                        .textInputAutocapitalization(.words)
                        .autocorrectionDisabled()
                    Button("Rechercher l'élève") { chercherEleves() }
                        .buttonStyle(.borderless)
                        .disabled(recherche || !FicheEleve.termeRecevable(termeEleve))
                    ForEach(eleves) { e in
                        Button { eleve = e } label: { Ligne(titre: FicheEleve.nomComplet(e), detail: e.classe) }
                            .buttonStyle(.borderless)
                            .accessibilityLabel("Choisir l'élève \(FicheEleve.nomComplet(e))")
                    }
                }
            }
            Section("Accompagnant") {
                if let a = agent {
                    Ligne(titre: a.nomAffiche, detail: a.fonctionLibelle)
                    Button("Changer d'accompagnant") { agent = nil; agents = [] }.buttonStyle(.borderless)
                } else {
                    TextField("Nom de l'accompagnant", text: $termeAgent)
                        .textInputAutocapitalization(.words)
                        .autocorrectionDisabled()
                    Button("Rechercher l'accompagnant") { chercherAgents() }
                        .buttonStyle(.borderless)
                        .disabled(recherche || Inclusion.net(termeAgent).unicodeScalars.count < 2)
                    ForEach(agents) { a in
                        Button { agent = a } label: { Ligne(titre: a.nomAffiche, detail: a.fonctionLibelle) }
                            .buttonStyle(.borderless)
                            .accessibilityLabel("Choisir l'accompagnant \(a.nomAffiche)")
                    }
                }
            }
            Section("Accompagnement") {
                Picker("Type", selection: $type) {
                    ForEach(InclusionAesh.types, id: \.self) { Text(Inclusion.libelleType($0)).tag($0) }
                }
                TextField("Minutes notifiées par semaine", text: $minutes).keyboardType(.numberPad)
                Toggle("Accompagnement temporaire", isOn: $temporaire)
                Toggle("Choisir la date de début", isOn: $debutPrecis)
                if debutPrecis { DatePicker("Début", selection: $du, displayedComponents: .date) }
            }
            Section {
                if tente, let e = erreurSaisie { MessageErreur(texte: e) }
                if let e = erreur { MessageErreur(texte: e) }
                Button("Affecter") {
                    tente = true
                    if erreurSaisie == nil { confirmer = true }
                }
                .buttonStyle(.borderless)
                .disabled(envoi)
            }
        }
        .confirmationDialog("Affecter cet accompagnant ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Affecter") { affecter() }
        } message: {
            Text("\(agent?.nomAffiche ?? "") accompagnera \(eleve.map { FicheEleve.nomComplet($0) } ?? ""). Il verra l'élève dans « Mes élèves ».")
        }
        .navigationTitle("Affecter un accompagnant")
        .masqueSiCapture()
    }

    private func chercherEleves() {
        recherche = true
        erreur = nil
        let terme = termeEleve
        Task { @MainActor in
            defer { recherche = false }
            erreur = await executerInclusion(modele, coupure: InclusionAesh.messageCoupure) {
                eleves = try await modele.client!.listerEleves(terme).eleves
            }
        }
    }

    private func chercherAgents() {
        recherche = true
        erreur = nil
        let terme = Inclusion.net(termeAgent)
        Task { @MainActor in
            defer { recherche = false }
            erreur = await executerInclusion(modele, coupure: InclusionAesh.messageCoupure) {
                agents = try await modele.client!.annuaire(recherche: terme)
            }
        }
    }

    private func affecter() {
        guard let e = eleve, let a = agent, let m = minutesSaisies else { return }
        let corps = InclusionAesh.corpsAffectation(eleveId: e.id, agentId: a.agentId, type: type, minutes: m, du: jourChoisi(), temporaire: temporaire)
        envoi = true
        erreur = nil
        resultat = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionAesh.messageCoupure) {
                let r = try await modele.cles.executer(InclusionAesh.intentionAffectation(corps)) { (k: String) async throws -> AccompagnementVue in
                    try await modele.client!.inclusionAffecter(corps, cle: k)
                }
                resultat = "Affectation enregistrée : \(a.nomAffiche) accompagne \(r.prenom) \(r.nom)."
                eleve = nil; eleves = []; agent = nil; agents = []
                minutes = ""; temporaire = false; debutPrecis = false; tente = false
            }
        }
    }
}

// MARK: - Synthèse

private struct EcranSyntheseAesh: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "inclusion-synthese-aesh", charger: {
                direct(try await lireOuVide([SyntheseAccompagnement]()) { try await modele.client!.inclusionSyntheseAccompagnement() })
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun accompagnement en cours.") }
                ForEach(liste) { s in
                    VStack(alignment: .leading, spacing: 2) {
                        Ligne(titre: "\(s.prenom) \(s.nom)",
                              detail: "\(InclusionAesh.libelleDuree(s.minutesNotifiees)) notifiées, \(InclusionAesh.libelleDuree(s.minutesPlanifiees)) planifiées")
                        if let alerte = InclusionAesh.alerteCouverture(s) { Text(alerte).font(.footnote).foregroundStyle(.orange) }
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
        .navigationTitle("Notifié et planifié")
        .masqueSiCapture()
    }
}
#endif
