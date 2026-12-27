#if os(iOS)
import ScolIACore
import SwiftUI

// Inclusion (socle 35, IN5a et IN5b), écrans du module « Réunions et bilans ». Direction et référent : retrouver les réunions d'un
// élève, planifier, reporter, annuler, convoquer, saisir la tenue (présences, décisions sans mesure), compte rendu, diffusion du
// relevé, demande de bilans. Professeurs : bilans à rédiger. « Mes convocations » de la famille et de l'élève est dans
// `InclusionIn10b.swift`. Santé indirecte : lecture à chaque ouverture auprès du serveur (jamais le cache hors ligne), aucun
// rafraîchissement automatique, texte saisi effacé à la fermeture, contenu masqué pendant une recopie d'écran. Le serveur décide de tout.

let ecranInclusionReunions = EcranDeclare(.inclusionReunions) { EcranInclusionReunions(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// 403 et 404 : pas d'oracle d'existence, une liste vide.
private func lireOuVide<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

private func jourTexte(_ d: Date) -> String {
    let c = Calendar.current.dateComponents([.year, .month, .day], from: d)
    return InclusionAesh.jourServeur(annee: c.year ?? 1970, mois: c.month ?? 1, jour: c.day ?? 1)
}

private func heureTexte(_ d: Date) -> String {
    let c = Calendar.current.dateComponents([.hour, .minute], from: d)
    return InclusionAesh.heureServeur(heures: c.hour ?? 0, minutes: c.minute ?? 0)
}

private struct DonneesReunions {
    let bilans: [BilanARediger]
    let gestion: Bool
}

struct EcranInclusionReunions: View {
    let modele: AppModele
    @State private var terme = ""
    @State private var cherche = ""

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "inclusion-reunions-accueil", charger: {
                let c = modele.client!
                let droits = (try? await c.mesDroits()) ?? []
                let gestion = droits.contains { $0.action == InclusionReunions.actionGestion }
                let bilans = try await lireOuVide([BilanARediger]()) { try await c.inclusionMesBilansARediger() }
                return direct(DonneesReunions(bilans: bilans, gestion: gestion))
            }) { d, _ in
                Section("Bilans à rédiger") {
                    if d.bilans.isEmpty { Text("Aucun bilan à rédiger.") }
                    ForEach(d.bilans) { b in
                        NavigationLink {
                            EcranRedigerBilan(modele: modele, bilan: b)
                        } label: {
                            Ligne(titre: "\(b.prenom) \(b.nom)", detail: InclusionReunions.detailBilan(b, dateFr: dateFr))
                        }
                    }
                }
                if d.gestion {
                    Section("Réunions d'un élève") {
                        TextField("Nom ou prénom de l'élève", text: $terme)
                            .textInputAutocapitalization(.words)
                            .autocorrectionDisabled()
                        Button("Rechercher") {
                            if FicheEleve.termeRecevable(terme) { cherche = terme.trimmingCharacters(in: .whitespaces) }
                        }
                        .buttonStyle(.borderless)
                        .disabled(!FicheEleve.termeRecevable(terme))
                    }
                    if !cherche.isEmpty {
                        Section("Résultats") {
                            ResultatsEleves(modele: modele, terme: cherche)
                        }
                    }
                }
            }
        }
        .navigationTitle("Réunions et bilans")
        .masqueSiCapture()
    }
}

private struct ResultatsEleves: View {
    let modele: AppModele
    let terme: String

    var body: some View {
        Chargeur(modele: modele, cle: "inclusion-reunions-eleves|\(terme)", charger: {
            direct(try await lireOuVide(EleveListe()) { try await modele.client!.listerEleves(terme) })
        }) { l, _ in
            if l.eleves.isEmpty { Text("Aucun élève trouvé.") }
            ForEach(l.eleves) { e in
                NavigationLink {
                    EcranReunionsEleve(modele: modele, eleve: e)
                } label: {
                    Ligne(titre: FicheEleve.nomComplet(e), detail: e.classe)
                }
            }
        }
    }
}

// MARK: - Réunions d'un élève

private struct EcranReunionsEleve: View {
    let modele: AppModele
    let eleve: EleveLigne
    @State private var version = 0

    var body: some View {
        List {
            Section {
                NavigationLink("Planifier une réunion") {
                    EcranPlanifier(modele: modele, eleve: eleve, apres: { version += 1 })
                }
            }
            Section("Réunions") {
                Chargeur(modele: modele, cle: "inclusion-reunions-\(eleve.id)#\(version)", charger: {
                    direct(try await lireOuVide([ReunionVue]()) { try await modele.client!.inclusionReunions(eleve: eleve.id) })
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucune réunion.") }
                    ForEach(liste) { r in
                        NavigationLink {
                            EcranReunion(modele: modele, depart: r, apres: { version += 1 })
                        } label: {
                            Ligne(titre: InclusionReunions.libelleNature(r.nature), detail: InclusionReunions.quand(r, dateFr: dateFr),
                                  droite: InclusionReunions.libelleStatut(r.statut))
                        }
                    }
                }
            }
        }
        .navigationTitle(FicheEleve.nomComplet(eleve))
        .masqueSiCapture()
    }
}

private struct EcranPlanifier: View {
    let modele: AppModele
    let eleve: EleveLigne
    let apres: () -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var nature = "equipe_educative"
    @State private var jour = Date()
    @State private var avecHeure = false
    @State private var heure = Date()
    @State private var lieu = ""
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?

    private var erreurSaisie: String? {
        InclusionReunions.erreurPlanification(eleveId: eleve.id, nature: nature, jour: jourTexte(jour), lieu: lieu)
    }

    var body: some View {
        Form {
            Section {
                Picker("Nature", selection: $nature) {
                    ForEach(InclusionReunions.natures, id: \.self) { Text(InclusionReunions.libelleNature($0)).tag($0) }
                }
                DatePicker("Jour", selection: $jour, in: Date()..., displayedComponents: .date)
                Toggle("Préciser l'heure", isOn: $avecHeure)
                if avecHeure { DatePicker("Heure", selection: $heure, displayedComponents: .hourAndMinute) }
                TextField("Lieu (facultatif)", text: $lieu)
            }
            Section {
                if let e = erreur ?? erreurSaisie { MessageErreur(texte: e) }
                Button("Planifier") { confirmer = true }
                    .buttonStyle(.borderless)
                    .disabled(envoi || erreurSaisie != nil)
            }
        }
        .confirmationDialog("Planifier cette réunion ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Planifier") { planifier() }
        } message: {
            Text("\(InclusionReunions.libelleNature(nature)) pour \(FicheEleve.nomComplet(eleve)). Personne n'est convoqué tant que vous n'avez pas ajouté de convoqués.")
        }
        .navigationTitle("Planifier")
        .masqueSiCapture()
    }

    private func planifier() {
        let corps = InclusionReunions.corpsPlanification(eleveId: eleve.id, nature: nature, jour: jourTexte(jour),
                                                         heure: avecHeure ? heureTexte(heure) : nil, lieu: lieu)
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                _ = try await modele.cles.executer(InclusionReunions.intentionPlanification(corps)) { (k: String) async throws -> ReunionVue in
                    try await modele.client!.inclusionPlanifier(corps, cle: k)
                }
                apres()
                dismiss()
            }
        }
    }
}

// MARK: - Une réunion

private struct EcranReunion: View {
    let modele: AppModele
    let depart: ReunionVue
    let apres: () -> Void
    @State private var courante: ReunionVue?
    @State private var annuler = false
    @State private var diffuser = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var message: String?
    @State private var terminee = false

    private var r: ReunionVue { courante ?? depart }

    var body: some View {
        List {
            Section {
                Ligne(titre: InclusionReunions.libelleNature(r.nature), detail: InclusionReunions.quand(r, dateFr: dateFr),
                      droite: terminee ? "Annulée" : InclusionReunions.libelleStatut(r.statut))
                if let n = InclusionReunions.libelleReports(r.reports) { Text(n).font(.footnote) }
                if let m = r.annuleeMotif { Text("Annulée : \(InclusionReunions.libelleMotifAnnulation(m))").font(.footnote) }
                if let d = r.diffuseLe { Text("Relevé diffusé le \(dateFr(d)).").font(.footnote) }
            }
            if let m = message { Section { Text(m).font(.headline) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section("Convoqués") {
                if r.convoques.isEmpty { Text("Personne n'est convoqué.") }
                ForEach(r.convoques) { c in
                    LigneConvoque(modele: modele, reunion: r, convoque: c, retirable: InclusionReunions.modifiable(r) && !terminee,
                                  apres: { courante = $0; apres() })
                }
                if InclusionReunions.modifiable(r) && !terminee {
                    NavigationLink("Convoquer un agent ou un intervenant") {
                        EcranConvoquer(modele: modele, reunion: r, apres: { courante = $0; apres() })
                    }
                    Text("La convocation de la famille et de l'élève se fait sur le site.").font(.footnote).foregroundStyle(.secondary)
                }
            }
            if !r.decisions.isEmpty {
                Section("Décisions") {
                    ForEach(Array(r.decisions.enumerated()), id: \.offset) { _, d in Text("• \(InclusionReunions.libelleDecision(d))") }
                }
            }
            if InclusionReunions.modifiable(r) && !terminee {
                Section("Actions") {
                    NavigationLink("Reporter") { EcranReporter(modele: modele, reunion: r, apres: { courante = $0; apres() }) }
                    NavigationLink("Saisir la tenue : présences et décisions") { EcranTenue(modele: modele, reunion: r, apres: { courante = $0; apres() }) }
                    Button("Annuler la réunion", role: .destructive) { annuler = true }
                        .buttonStyle(.borderless)
                        .disabled(envoi)
                }
            }
            Section("Bilans et compte rendu") {
                NavigationLink("Bilans des professeurs") { EcranBilansReunion(modele: modele, reunion: r) }
                NavigationLink("Comptes rendus") { EcranComptesRendus(modele: modele, reunion: r) }
                if InclusionReunions.diffusable(r) {
                    Button("Diffuser le relevé aux convoqués") { diffuser = true }
                        .buttonStyle(.borderless)
                        .disabled(envoi)
                }
            }
        }
        .confirmationDialog("Annuler cette réunion ?", isPresented: $annuler, titleVisibility: .visible) {
            ForEach(InclusionReunions.motifsAnnulation, id: \.self) { motif in
                Button(InclusionReunions.libelleMotifAnnulation(motif), role: .destructive) { annulerReunion(motif) }
            }
        } message: {
            Text("Choisissez le motif. Les convoqués seront prévenus ; l'annulation ne peut pas être défaite ici.")
        }
        .confirmationDialog("Diffuser le relevé ?", isPresented: $diffuser, titleVisibility: .visible) {
            Button("Diffuser") { diffuserReleve() }
        } message: {
            Text("Les convoqués verront les décisions codées de la réunion. Le compte rendu n'est jamais diffusé. Cette diffusion est définitive.")
        }
        .navigationTitle("Réunion")
        .masqueSiCapture()
    }

    private func annulerReunion(_ motif: String) {
        let corps = AnnulerBody(motif: motif)
        let id = r.id
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                try await modele.cles.executer(InclusionReunions.intentionAnnulation(id, corps)) { (k: String) async throws -> Void in
                    try await modele.client!.inclusionAnnuler(id, corps, cle: k)
                }
                terminee = true
                message = "La réunion est annulée."
                apres()
            }
        }
    }

    private func diffuserReleve() {
        let id = r.id
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                try await modele.cles.executer(InclusionReunions.intentionDiffusion(id)) { (k: String) async throws -> Void in
                    try await modele.client!.inclusionDiffuser(id, cle: k)
                }
                message = "Le relevé est diffusé."
                apres()
            }
        }
    }
}

private struct LigneConvoque: View {
    let modele: AppModele
    let reunion: ReunionVue
    let convoque: ConvoqueVue
    let retirable: Bool
    let apres: (ReunionVue) -> Void
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Ligne(titre: InclusionReunions.nomConvoque(convoque), detail: InclusionReunions.libelleQualite(convoque.qualite),
                  droite: convoque.present == nil ? nil : InclusionReunions.libellePresence(convoque))
            if let e = erreur { MessageErreur(texte: e) }
            if retirable {
                Button("Retirer de la convocation", role: .destructive) { confirmer = true }
                    .buttonStyle(.borderless)
                    .disabled(envoi)
                    .accessibilityLabel("Retirer \(InclusionReunions.nomConvoque(convoque)) de la convocation")
            }
        }
        .confirmationDialog("Retirer cette personne ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Retirer", role: .destructive) { retirer() }
        } message: {
            Text("\(InclusionReunions.nomConvoque(convoque)) ne sera plus convoqué(e) à cette réunion.")
        }
    }

    private func retirer() {
        let id = reunion.id
        let participant = convoque.id
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                try await modele.cles.executer(InclusionReunions.intentionDeconvocation(id, participant: participant)) { (k: String) async throws -> Void in
                    try await modele.client!.inclusionDeconvoquer(id, participant: participant, cle: k)
                }
                // Relit la réunion pour rendre la liste à jour ; une réponse vide ou refusée laisse l'écran tel quel.
                if let liste = try? await modele.client!.inclusionReunions(eleve: reunion.eleveId), let v = liste.first(where: { $0.id == id }) {
                    apres(v)
                }
            }
        }
    }
}

private struct EcranConvoquer: View {
    let modele: AppModele
    let reunion: ReunionVue
    let apres: (ReunionVue) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var qualite = "professeur"
    @State private var externe = false
    @State private var termeAgent = ""
    @State private var agents: [AgentResume] = []
    @State private var agent: AgentResume?
    @State private var nomExterne = ""
    @State private var confirmer = false
    @State private var envoi = false
    @State private var recherche = false
    @State private var erreur: String?

    private var erreurSaisie: String? {
        InclusionReunions.erreurConvocation(qualite: qualite, agentId: externe ? nil : agent?.agentId, nomExterne: externe ? nomExterne : nil)
    }

    var body: some View {
        Form {
            Section {
                Picker("Qualité", selection: $qualite) {
                    ForEach(InclusionReunions.qualitesPersonnel, id: \.self) { Text(InclusionReunions.libelleQualite($0)).tag($0) }
                }
                Picker("Convoqué", selection: $externe) {
                    Text("Agent de l'établissement").tag(false)
                    Text("Intervenant extérieur").tag(true)
                }
                .pickerStyle(.segmented)
            }
            if externe {
                Section("Intervenant extérieur") {
                    TextField("Nom et fonction", text: $nomExterne)
                }
            } else {
                Section("Agent") {
                    if let a = agent {
                        Ligne(titre: a.nomAffiche, detail: a.fonctionLibelle)
                        Button("Changer d'agent") { agent = nil; agents = [] }.buttonStyle(.borderless)
                    } else {
                        TextField("Nom de l'agent", text: $termeAgent).textInputAutocapitalization(.words).autocorrectionDisabled()
                        Button("Rechercher") { chercher() }
                            .buttonStyle(.borderless)
                            .disabled(recherche || Inclusion.net(termeAgent).unicodeScalars.count < 2)
                        ForEach(agents) { a in
                            Button { agent = a } label: { Ligne(titre: a.nomAffiche, detail: a.fonctionLibelle) }
                                .buttonStyle(.borderless)
                                .accessibilityLabel("Choisir \(a.nomAffiche)")
                        }
                    }
                }
            }
            Section {
                if let e = erreur ?? erreurSaisie { MessageErreur(texte: e) }
                Button("Convoquer") { confirmer = true }
                    .buttonStyle(.borderless)
                    .disabled(envoi || erreurSaisie != nil)
            }
        }
        .confirmationDialog("Convoquer cette personne ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Convoquer") { convoquer() }
        } message: {
            Text("Elle sera prévenue de la réunion de \(reunion.prenom) \(reunion.nom).")
        }
        .navigationTitle("Convoquer")
        .masqueSiCapture()
    }

    private func chercher() {
        recherche = true
        erreur = nil
        let terme = Inclusion.net(termeAgent)
        Task { @MainActor in
            defer { recherche = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                agents = try await modele.client!.annuaire(recherche: terme)
            }
        }
    }

    private func convoquer() {
        let corps = InclusionReunions.corpsConvocation(qualite: qualite, agentId: externe ? nil : agent?.agentId, nomExterne: externe ? nomExterne : nil)
        let id = reunion.id
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                let v = try await modele.cles.executer(InclusionReunions.intentionConvocation(id, corps)) { (k: String) async throws -> ReunionVue in
                    try await modele.client!.inclusionConvoquer(id, corps, cle: k)
                }
                apres(v)
                dismiss()
            }
        }
    }
}

private struct EcranReporter: View {
    let modele: AppModele
    let reunion: ReunionVue
    let apres: (ReunionVue) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var jour = Date()
    @State private var avecHeure = false
    @State private var heure = Date()
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Form {
            Section {
                DatePicker("Nouveau jour", selection: $jour, in: Date()..., displayedComponents: .date)
                Toggle("Préciser l'heure", isOn: $avecHeure)
                if avecHeure { DatePicker("Heure", selection: $heure, displayedComponents: .hourAndMinute) }
            }
            Section {
                if let e = erreur { MessageErreur(texte: e) }
                Button("Reporter") { confirmer = true }.buttonStyle(.borderless).disabled(envoi)
            }
        }
        .confirmationDialog("Reporter cette réunion ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Reporter") { reporter() }
        } message: {
            Text("Les convoqués seront prévenus de la nouvelle date. Une réunion ne se reporte que cinq fois.")
        }
        .navigationTitle("Reporter")
        .masqueSiCapture()
    }

    private func reporter() {
        let corps = ReporterBody(jour: jourTexte(jour), heure: avecHeure ? heureTexte(heure) : nil)
        let id = reunion.id
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                let v = try await modele.cles.executer(InclusionReunions.intentionReport(id, corps)) { (k: String) async throws -> ReunionVue in
                    try await modele.client!.inclusionReporter(id, corps, cle: k)
                }
                apres(v)
                dismiss()
            }
        }
    }
}

/// Présences (une valeur explicite par convoqué) et décisions codées sans mesure du catalogue.
private struct EcranTenue: View {
    let modele: AppModele
    let reunion: ReunionVue
    let apres: (ReunionVue) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var presences: [String: Bool] = [:]
    @State private var decisions = Set<String>()
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?

    private var erreurSaisie: String? { InclusionReunions.erreurTenue(reunion, presences: presences) }

    var body: some View {
        Form {
            Section("Présences") {
                if reunion.convoques.isEmpty { Text("Aucun convoqué.") }
                ForEach(reunion.convoques) { c in
                    VStack(alignment: .leading) {
                        Text(InclusionReunions.nomConvoque(c))
                        Picker("Présence de \(InclusionReunions.nomConvoque(c))", selection: Binding<Bool?>(get: { presences[c.id] }, set: { presences[c.id] = $0 })) {
                            Text("Non saisie").tag(Bool?.none)
                            Text("Présent").tag(Bool?.some(true))
                            Text("Absent").tag(Bool?.some(false))
                        }
                        .pickerStyle(.segmented)
                    }
                }
            }
            Section("Décisions prises") {
                ForEach(InclusionReunions.decisionsSansMesure, id: \.self) { d in
                    Toggle(InclusionReunions.libelleDecision(DecisionConvocation(decision: d)), isOn: Binding(
                        get: { decisions.contains(d) },
                        set: { if $0 { _ = decisions.insert(d) } else { _ = decisions.remove(d) } }))
                }
                Text("Les mesures ajoutées ou retirées se saisissent sur le site.").font(.footnote).foregroundStyle(.secondary)
            }
            Section {
                if tente, let e = erreurSaisie { MessageErreur(texte: e) }
                if let e = erreur { MessageErreur(texte: e) }
                Button("Enregistrer la tenue") {
                    tente = true
                    if erreurSaisie == nil { confirmer = true }
                }
                .buttonStyle(.borderless)
                .disabled(envoi)
            }
        }
        .confirmationDialog("Enregistrer la tenue ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") { enregistrer() }
        } message: {
            Text("La réunion passera à « Tenue ». Les présences et les décisions seront figées.")
        }
        .navigationTitle("Tenue de la réunion")
        .masqueSiCapture()
    }

    private func enregistrer() {
        let corps = InclusionReunions.corpsTenue(presences: presences, decisions: InclusionReunions.decisionsSansMesure.filter { decisions.contains($0) })
        let id = reunion.id
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                let v = try await modele.cles.executer(InclusionReunions.intentionTenue(id, corps)) { (k: String) async throws -> ReunionVue in
                    try await modele.client!.inclusionTenir(id, corps, cle: k)
                }
                apres(v)
                dismiss()
            }
        }
    }
}

// MARK: - Comptes rendus

private struct EcranComptesRendus: View {
    let modele: AppModele
    let reunion: ReunionVue
    @State private var texte = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var avertissement = false
    @State private var enregistre = false
    @State private var version = 0

    private var erreurTexte: String? { InclusionReunions.erreurCompteRendu(texte) }

    var body: some View {
        List {
            Section("Ajouter un compte rendu") {
                TextField("Compte rendu (\(InclusionReunions.compteRenduMax) caractères au plus)", text: $texte, axis: .vertical).lineLimit(4...14)
                Text(tente ? (erreurTexte ?? "") : "Décrivez les décisions et les suites, sans nommer de trouble ni de diagnostic.")
                    .font(.footnote).foregroundStyle(tente && erreurTexte != nil ? .red : .secondary)
                if let e = erreur { MessageErreur(texte: e) }
                if enregistre { Text("Compte rendu enregistré.").font(.headline) }
                if avertissement { Text(InclusionReunions.mentionAvertissement).font(.footnote).foregroundStyle(.orange) }
                Button("Enregistrer le compte rendu") {
                    tente = true
                    if erreurTexte == nil { confirmer = true }
                }
                .buttonStyle(.borderless)
                .disabled(envoi)
            }
            Section("Comptes rendus enregistrés") {
                Chargeur(modele: modele, cle: "inclusion-comptes-rendus-\(reunion.id)#\(version)", charger: {
                    direct(try await lireOuVide([CompteRenduVue]()) { try await modele.client!.inclusionComptesRendus(reunion.id) })
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun compte rendu.") }
                    ForEach(liste) { c in Ligne(titre: c.texte, detail: "Le \(dateFr(c.le))") }
                }
            }
        }
        .confirmationDialog("Enregistrer ce compte rendu ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") { enregistrer() }
        } message: {
            Text("Il sera ajouté au dossier de \(reunion.prenom) \(reunion.nom), sans modification possible. Il n'est jamais diffusé aux convoqués.")
        }
        .navigationTitle("Comptes rendus")
        .masqueSiCapture()
    }

    private func enregistrer() {
        let corps = InclusionReunions.corpsCompteRendu(texte)
        let id = reunion.id
        envoi = true
        erreur = nil
        enregistre = false
        avertissement = false
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                let r = try await modele.cles.executer(InclusionReunions.intentionCompteRendu(id, corps)) { (k: String) async throws -> CompteRenduAjoute in
                    try await modele.client!.inclusionAjouterCompteRendu(id, corps, cle: k)
                }
                avertissement = r.avertissement
                enregistre = true
                texte = ""
                tente = false
                version += 1
            }
        }
    }
}

// MARK: - Bilans

private struct EcranBilansReunion: View {
    let modele: AppModele
    let reunion: ReunionVue
    @State private var version = 0
    @State private var avecLimite = false
    @State private var limite = Date()
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var message: String?

    var body: some View {
        List {
            if InclusionReunions.modifiable(reunion) {
                Section("Demander les bilans") {
                    Toggle("Fixer une date limite", isOn: $avecLimite)
                    if avecLimite { DatePicker("Avant le", selection: $limite, in: Date()..., displayedComponents: .date) }
                    if let e = erreur { MessageErreur(texte: e) }
                    if let m = message { Text(m).font(.headline) }
                    Button("Demander aux professeurs") { confirmer = true }
                        .buttonStyle(.borderless)
                        .disabled(envoi)
                }
            }
            Chargeur(modele: modele, cle: "inclusion-bilans-\(reunion.id)#\(version)", charger: {
                direct(try await lireOuVide(BilansReunion(demande: nil, bilans: [])) { try await modele.client!.inclusionBilans(reunion.id) })
            }) { b, _ in
                if let d = b.demande {
                    Section {
                        Text(d.limite.map { "Bilans demandés, à rendre avant le \(dateFr($0))." } ?? "Bilans demandés.")
                    }
                }
                Section("Bilans reçus") {
                    if b.bilans.isEmpty { Text("Aucun bilan reçu.") }
                    ForEach(b.bilans) { x in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(x.matiere).font(.headline)
                            Text(x.texte)
                            Text("Le \(dateFr(x.le))").font(.footnote).foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .confirmationDialog("Demander les bilans ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Demander") { demander() }
        } message: {
            Text("Les professeurs de \(reunion.prenom) \(reunion.nom) seront invités à rédiger un bilan avant la réunion.")
        }
        .navigationTitle("Bilans")
        .masqueSiCapture()
    }

    private func demander() {
        let corps = DemanderBilansBody(limite: avecLimite ? jourTexte(limite) : nil)
        let id = reunion.id
        envoi = true
        erreur = nil
        message = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                _ = try await modele.cles.executer(InclusionReunions.intentionDemandeBilans(id, corps)) { (k: String) async throws -> BilanDemande in
                    try await modele.client!.inclusionDemanderBilans(id, corps, cle: k)
                }
                message = "Les bilans sont demandés."
                version += 1
            }
        }
    }
}

private struct EcranRedigerBilan: View {
    let modele: AppModele
    let bilan: BilanARediger
    @State private var matiere = ""
    @State private var texte = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var envoyes: [String] = []

    private var erreurSaisie: String? { InclusionReunions.erreurBilan(matiere: matiere, texte: texte) }

    var body: some View {
        Form {
            Section {
                Text(InclusionReunions.detailBilan(bilan, dateFr: dateFr)).font(.footnote)
                if !envoyes.isEmpty { Text("Envoyé : " + envoyes.joined(separator: ", ")).font(.footnote) }
            }
            Section("Mon bilan") {
                TextField("Matière", text: $matiere)
                TextField("Bilan (\(InclusionReunions.bilanMax) caractères au plus)", text: $texte, axis: .vertical).lineLimit(4...14)
                Text(tente ? (erreurSaisie ?? "") : "Décrivez ce qui fonctionne et ce qui est difficile en classe, sans nommer de trouble ni de diagnostic.")
                    .font(.footnote).foregroundStyle(tente && erreurSaisie != nil ? .red : .secondary)
                if let e = erreur { MessageErreur(texte: e) }
                Button("Envoyer le bilan") {
                    tente = true
                    if erreurSaisie == nil { confirmer = true }
                }
                .buttonStyle(.borderless)
                .disabled(envoi)
            }
        }
        .confirmationDialog("Envoyer ce bilan ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { envoyer() }
        } message: {
            Text("Il sera lu par l'équipe de la réunion de \(bilan.prenom) \(bilan.nom), sans modification possible.")
        }
        .navigationTitle("Bilan de \(bilan.prenom) \(bilan.nom)")
        .masqueSiCapture()
    }

    private func envoyer() {
        let corps = InclusionReunions.corpsBilan(matiere: matiere, texte: texte)
        let id = bilan.reunionId
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            erreur = await executerInclusion(modele, coupure: InclusionReunions.messageCoupure) {
                _ = try await modele.cles.executer(InclusionReunions.intentionBilan(id, corps)) { (k: String) async throws -> CreeBody in
                    try await modele.client!.inclusionSaisirBilan(id, corps, cle: k)
                }
                envoyes.append(corps.matiere)
                matiere = ""
                texte = ""
                tente = false
            }
        }
    }
}
#endif
