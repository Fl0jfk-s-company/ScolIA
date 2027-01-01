#if os(iOS)
import ScolIACore
import SwiftUI
import UIKit

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Nom d'un élève de la file (fiche allégée) ; « Élève » si le serveur ne le rend pas (élève protégé : jamais d'indice).
private struct NomEleve: View {
    let modele: AppModele
    let id: String
    @State private var nom = "Élève"
    var body: some View {
        Text(nom).font(Academie.police(.headline))
            .task {
                if let f = try? await modele.client!.ficheEleve(id) { nom = "\(f.prenom) \(f.nom)" + (f.classe.map { " (\($0))" } ?? "") }
            }
    }
}

/// Suivi des élèves, côté personnel (socle 36, SO10 mobile), miroir de `SuiviPersonnel.kt` : signaler une préoccupation,
/// traiter les demandes et préoccupations adressées, tenir l'agenda. Aucune notification ni cache hors ligne.
struct EcranSuiviPersonnel: View {
    let modele: AppModele
    @State private var onglet = "signaler"

    var body: some View {
        VStack(spacing: 0) {
            Picker("Section", selection: $onglet) {
                Text("Signaler").tag("signaler")
                Text("À traiter").tag("traiter")
                Text("Agenda").tag("agenda")
            }
            .pickerStyle(.segmented)
            .padding()
            switch onglet {
            case "signaler": OngletSignaler(modele: modele)
            case "traiter": OngletTraiter(modele: modele)
            default: OngletAgenda(modele: modele)
            }
        }
        .navigationTitle("Suivi des élèves")
        .masqueSiCapture()
    }
}

@MainActor
private func gerer(_ modele: AppModele, _ e: Error, _ erreur: inout String?) {
    switch e {
    case ErreurApi.nonAuthentifie: modele.sessionPerdue()
    case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m
    case ErreurApi.horsLigne: erreur = "Pas de réseau : rien n'est parti. Réessaie, ce ne sera pas envoyé deux fois."
    default: erreur = e.localizedDescription
    }
}

private struct OngletSignaler: View {
    let modele: AppModele
    @State private var recherche = ""
    @State private var trouves: [EleveLigne] = []
    @State private var eleve: EleveLigne?
    @State private var cercle = "protection"
    @State private var origine = "direct"
    @State private var danger = false
    @State private var texte = ""
    @State private var envoyee: String?
    @State private var appareil = false
    @State private var messagePhoto: String?
    @State private var tente = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?

    var body: some View {
        let e = SuiviPersonnel.erreurSignalement(eleveChoisi: eleve != nil, texte: texte)
        List {
            Section { Text(SuiviPersonnel.rappel) }
            if let r = resultat { Section { Text(r).font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently) } }
            if let id = envoyee {
                Section {
                    if UIImagePickerController.isSourceTypeAvailable(.camera) {
                        Button("Joindre une photo") { appareil = true }.accessibilityIdentifier("suivi-capture")
                    }
                    if let m = messagePhoto { Text(m) }
                }
                .fullScreenCover(isPresented: $appareil) {
                    AppareilPhotoJointe { image in
                        appareil = false
                        if let image { Task { await joindre(image, id) } }
                    }
                    .ignoresSafeArea()
                }
            }
            if let m = erreur { Section { MessageErreur(texte: m) } }
            Section("Élève concerné") {
                if let choisi = eleve {
                    Text("\(choisi.prenom) \(choisi.nom)" + (choisi.classe.map { " (\($0))" } ?? ""))
                    Button("Changer d'élève") { eleve = nil }
                } else {
                    TextField("Nom de l'élève", text: $recherche)
                    Button("Chercher") { Task { await chercher() } }
                    ForEach(trouves) { t in
                        Button("\(t.prenom) \(t.nom)" + (t.classe.map { " (\($0))" } ?? "")) { eleve = t }
                    }
                }
            }
            Section("À qui le confier ?") {
                Picker("Destinataire", selection: $cercle) { ForEach(SuiviPersonnel.destinataires) { Text($0.libelle).tag($0.code) } }
                Picker("Origine", selection: $origine) { ForEach(SuiviPersonnel.origines) { Text($0.libelle).tag($0.code) } }
                Toggle("Danger immédiat (j'ai aussi appelé le 15 ou le 17)", isOn: $danger)
            }
            Section("Ce que j'ai vu ou entendu") {
                TextField("Décris les faits", text: $texte, axis: .vertical).lineLimit(4...12)
                    .onChange(of: texte) { _, t in modele.garderBrouillonPreoccupation(t) }
                if tente, let e { Text(e).foregroundStyle(.red) }
                Button("Transmettre") {
                    tente = true
                    if e == nil { Task { await envoyer() } }
                }
                .disabled(envoi)
            }
        }
        .onAppear { if texte.isEmpty { texte = modele.brouillonPreoccupation() } }
    }

    /// La photo part aussitôt et n'est jamais écrite sur l'appareil ni dans la galerie (R-SOC34).
    @MainActor
    private func joindre(_ image: UIImage, _ id: String) async {
        guard let octets = preparerImage(image) else { messagePhoto = "Image illisible."; return }
        do {
            let corps = CaptureBody(nom: "capture.jpg", contenuBase64: octets.base64EncodedString())
            _ = try await modele.cles.executer("suivi-capture:\(id):\(octets.count)") { (k: String) async throws -> Bool in
                try await modele.client!.joindreCapture(id, corps, cle: k)
                return true
            }
            messagePhoto = "Photo jointe."
        } catch { gerer(modele, error, &erreur) }
    }

    @MainActor
    private func chercher() async {
        erreur = nil
        do { trouves = try await modele.client!.listerEleves(recherche).eleves } catch { gerer(modele, error, &erreur) }
    }

    @MainActor
    private func envoyer() async {
        guard let cible = eleve else { return }
        let corps = SuiviPersonnel.corpsSignalement(eleveId: cible.id, origine: origine, cercle: cercle, danger: danger, texte: texte)
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let cree = try await modele.cles.executer(SuiviPersonnel.intention(corps)) { (k: String) async throws -> CreeSuivi in
                try await modele.client!.signalerPreoccupation(corps, cle: k)
            }
            envoyee = cree.id
            messagePhoto = nil
            modele.garderBrouillonPreoccupation("")
            resultat = "C'est transmis. Seuls les destinataires choisis le liront."
            texte = ""; danger = false; eleve = nil; trouves = []; tente = false
        } catch { gerer(modele, error, &erreur) }
    }
}

/// Raccourci depuis une ligne d'appel (SO3) : l'élève et l'origine suivent, le texte part aux seuls destinataires
/// choisis et ne reste ni dans l'appel ni sur le téléphone.
struct BoutonPreoccupation: View {
    let modele: AppModele
    let eleveId: String
    let nom: String
    @State private var ouvert = false

    var body: some View {
        Button("Signaler une inquiétude") { ouvert = true }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("preoccupation-\(eleveId)")
            .sheet(isPresented: $ouvert) { FormulairePreoccupation(modele: modele, eleveId: eleveId, nom: nom) { ouvert = false } }
    }
}

private struct FormulairePreoccupation: View {
    let modele: AppModele
    let eleveId: String
    let nom: String
    let fermer: () -> Void
    @State private var cercle = "protection"
    @State private var danger = false
    @State private var texte = ""
    @State private var envoi = false
    @State private var tente = false
    @State private var parti = false
    @State private var erreur: String?

    private var manque: String? { SuiviPersonnel.erreurSignalement(eleveChoisi: true, texte: texte) }

    var body: some View {
        NavigationStack {
            Form {
                if parti {
                    Section { Text("C'est transmis. Seuls les destinataires choisis le liront.") }
                } else {
                    Section {
                        Text(SuiviPersonnel.rappel).font(Academie.police(.footnote))
                        Picker("Destinataire", selection: $cercle) { ForEach(SuiviPersonnel.destinataires) { Text($0.libelle).tag($0.code) } }
                        Toggle("Danger immédiat (j'ai aussi appelé le 15 ou le 17)", isOn: $danger)
                    }
                    Section("Ce que j'ai vu ou entendu") {
                        TextField("Décris les faits", text: $texte, axis: .vertical).lineLimit(4...12)
                            .accessibilityIdentifier("preoccupation-texte")
                        if tente, let manque { Text(manque).foregroundStyle(.red) }
                        if let erreur { MessageErreur(texte: erreur) }
                    }
                }
            }
            .navigationTitle(nom)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(parti ? "Fermer" : "Annuler") { fermer() }.disabled(envoi) }
                if !parti {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Transmettre") {
                            tente = true
                            if manque == nil { Task { await envoyer() } }
                        }
                        .disabled(envoi)
                    }
                }
            }
        }
    }

    @MainActor
    private func envoyer() async {
        let corps = SuiviPersonnel.corpsSignalement(eleveId: eleveId, origine: "appel", cercle: cercle, danger: danger, texte: texte)
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(SuiviPersonnel.intention(corps)) { (k: String) async throws -> CreeSuivi in
                try await modele.client!.signalerPreoccupation(corps, cle: k)
            }
            parti = true
        } catch { gerer(modele, error, &erreur) }
    }
}

private struct OngletTraiter: View {
    let modele: AppModele
    @State private var version = 0
    @State private var erreur: String?
    @State private var ouvertePreoc: String?
    @State private var ouverteDemande: String?
    @State private var reponses: [String: String] = [:]
    @State private var validateur = false

    var body: some View {
        List {
            if let m = erreur { Section { MessageErreur(texte: m) } }
            if validateur {
                ValidationsIp(modele: modele, version: version) { id in
                    agir("suivi-ip-validation:\(id):\(version)") { k in try await modele.client!.validerIp(id, cle: k) }
                }
            }
            Section("Préoccupations") {
                Chargeur(modele: modele, cle: "suivi-preoc#\(version)", charger: {
                    direct(SuiviPersonnel.ordonnerPreoccupations((try? await modele.client!.preoccupationsAtraiter()) ?? []))
                }) { lignes, _ in
                    if lignes.isEmpty { Text("Aucune préoccupation à traiter.") }
                    ForEach(lignes) { p in preoccupation(p) }
                }
            }
            Section("Demandes « parler à quelqu'un »") {
                Chargeur(modele: modele, cle: "suivi-dem#\(version)", charger: {
                    direct(SuiviPersonnel.ordonnerDemandes((try? await modele.client!.demandesAtraiter()) ?? []))
                }) { lignes, _ in
                    if lignes.isEmpty { Text("Aucune demande à traiter.") }
                    ForEach(lignes) { d in demande(d) }
                }
            }
        }
        .task { validateur = ((try? await modele.client!.mesDroits()) ?? []).contains { $0.action == SuiviPersonnel.droitValiderIp } }
    }

    private func preoccupation(_ p: LignePreoccupation) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            NomEleve(modele: modele, id: p.eleveId)
            Text(SuiviPersonnel.titrePreoccupation(p)).foregroundStyle(p.dangerImmediat ? .red : .primary)
            Text(SuiviPersonnel.statutPreoccupation(p)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
            if ouvertePreoc == p.id {
                Chargeur(modele: modele, cle: "suivi-preoc-detail-\(p.id)#\(version)", charger: {
                    direct(try await modele.client!.lirePreoccupation(p.id))
                }) { d, _ in
                    Text(d.texte)
                    ForEach(d.complements, id: \.self) { Text("+ \($0)") }
                }
            }
            HStack {
                Button(ouvertePreoc == p.id ? "Masquer" : "Lire") { ouvertePreoc = ouvertePreoc == p.id ? nil : p.id }
                if p.priseLe == nil {
                    Button("Je la prends") { agir("suivi-preoc-prise:\(p.id)") { k in try await modele.client!.prendrePreoccupation(p.id, cle: k) } }
                }
            }
            .buttonStyle(.bordered)
            if p.priseLe != nil && p.orientationCode == nil {
                Text("Orienter vers :")
                ForEach(SuiviPersonnel.orientations.filter { $0.code != "sans_suite" }) { o in
                    Button(o.libelle) { orienter(p, o.code, nil) }.buttonStyle(.bordered)
                }
                ForEach(SuiviPersonnel.motifsSansSuite) { m in
                    Button("Sans suite : \(m.libelle)") { orienter(p, "sans_suite", m.code) }.buttonStyle(.bordered)
                }
            }
        }
        .accessibilityElement(children: .contain)
    }

    private func demande(_ d: LigneDemande) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            NomEleve(modele: modele, id: d.eleveId)
            Text(SuiviPersonnel.titreDemande(d))
            Text(SuiviPersonnel.statutDemande(d)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
            if d.clotureeLe == nil {
                if ouverteDemande == d.id {
                    Chargeur(modele: modele, cle: "suivi-dem-detail-\(d.id)#\(version)", charger: {
                        direct(try await modele.client!.lireDemande(d.id))
                    }) { det, _ in
                        Text(det.message ?? "(aucun message)")
                        ForEach(det.reponses, id: \.le) { Text("« \($0.texte) »") }
                    }
                }
                HStack {
                    Button(ouverteDemande == d.id ? "Masquer" : "Lire") { ouverteDemande = ouverteDemande == d.id ? nil : d.id }
                    if d.priseLe == nil {
                        Button("Je la prends") { agir("suivi-dem-prise:\(d.id)") { k in try await modele.client!.prendreDemande(d.id, cle: k) } }
                    } else {
                        Button("Terminer") { agir("suivi-dem-cloture:\(d.id)") { k in try await modele.client!.cloturerDemande(d.id, cle: k) } }
                    }
                }
                .buttonStyle(.bordered)
                if d.priseLe != nil {
                    let texte = Binding(get: { reponses[d.id] ?? "" }, set: { reponses[d.id] = $0 })
                    TextField("Ta réponse à l'élève", text: texte, axis: .vertical).lineLimit(2...8)
                    if let m = SuiviPersonnel.erreurReponse(texte.wrappedValue), !texte.wrappedValue.isEmpty { Text(m).foregroundStyle(.red) }
                    Button("Répondre") {
                        let t = texte.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines)
                        if SuiviPersonnel.erreurReponse(t) == nil {
                            agir("suivi-dem-reponse:\(d.id):\(t)") { k in try await modele.client!.repondreDemande(d.id, texte: t, cle: k) }
                            reponses[d.id] = ""
                        }
                    }
                    .buttonStyle(.bordered)
                }
            }
        }
        .accessibilityElement(children: .contain)
    }

    private func orienter(_ p: LignePreoccupation, _ code: String, _ motif: String?) {
        let corps = SuiviPersonnel.corpsOrientation(code, motif: motif)
        agir("suivi-preoc-orient:\(p.id):\(code):\(motif ?? "")") { k in _ = try await modele.client!.orienterPreoccupation(p.id, corps, cle: k) }
    }

    private func agir(_ intention: String, _ appel: @escaping (String) async throws -> Void) {
        Task { @MainActor in
            erreur = nil
            do {
                _ = try await modele.cles.executer(intention) { (k: String) async throws -> Bool in try await appel(k); return true }
                version += 1
            } catch { gerer(modele, error, &erreur) }
        }
    }
}

private struct OngletAgenda: View {
    let modele: AppModele
    @State private var version = 0
    @State private var erreur: String?
    @State private var billets: Set<String> = []

    var body: some View {
        List {
            if let m = erreur { Section { MessageErreur(texte: m) } }
            Section("Mes rendez-vous") {
                Chargeur(modele: modele, cle: "suivi-agenda#\(version)", charger: {
                    direct(SuiviPersonnel.ordonnerAgenda((try? await modele.client!.agendaSuivi()) ?? []))
                }) { rdvs, _ in
                    if rdvs.isEmpty { Text("Aucun rendez-vous.") }
                    ForEach(rdvs) { r in
                        VStack(alignment: .leading, spacing: 6) {
                            NomEleve(modele: modele, id: r.eleveId)
                            Text(SuiviPersonnel.libelleRdv(r))
                            if SuiviPersonnel.billetPossible(r) {
                                if billets.contains(r.id) {
                                    Text("Billet émis : l'appel affiche « sortie autorisée ».")
                                } else {
                                    Button("Billet de sortie") { billet(r) }.buttonStyle(.bordered)
                                }
                            }
                            HStack {
                                ForEach(SuiviPersonnel.etatsPossibles(r)) { e in
                                    Button(e.libelle) { changer(r, e.code) }
                                }
                            }
                            .buttonStyle(.bordered)
                        }
                        .accessibilityElement(children: .contain)
                    }
                }
            }
        }
    }

    @MainActor
    private func billet(_ r: RdvAgenda) {
        Task {
            erreur = nil
            do {
                _ = try await modele.cles.executer("suivi-rdv-billet:\(r.id)") { (k: String) async throws -> Bool in
                    try await modele.client!.billetSortie(r.id, cle: k)
                    return true
                }
                billets.insert(r.id)
            } catch { gerer(modele, error, &erreur) }
        }
    }

    @MainActor
    private func changer(_ r: RdvAgenda, _ etat: String) {
        Task {
            erreur = nil
            do {
                _ = try await modele.cles.executer("suivi-rdv-etat:\(r.id):\(etat)") { (k: String) async throws -> Bool in
                    try await modele.client!.etatRdvSuivi(r.id, etat: etat, cle: k)
                    return true
                }
                version += 1
            } catch { gerer(modele, error, &erreur) }
        }
    }
}

/// Validation d'une information préoccupante par le décideur de la cellule : lecture puis geste, sans copie sur l'appareil.
private struct ValidationsIp: View {
    let modele: AppModele
    let version: Int
    let valider: (String) -> Void
    @State private var ouvert: String?

    var body: some View {
        Section("Informations préoccupantes à valider") {
            Chargeur(modele: modele, cle: "suivi-ip#\(version)", charger: {
                direct(SuiviPersonnel.aValider((try? await modele.client!.dossiersProtection()) ?? []))
            }) { dossiers, _ in
                if dossiers.isEmpty { Text("Rien à valider.") }
                ForEach(dossiers) { d in ligne(d) }
            }
        }
    }

    private func ligne(_ d: DossierIp) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            NomEleve(modele: modele, id: d.eleveId)
            Text(SuiviPersonnel.libelleNatureIp(d.nature))
            if ouvert == d.id {
                Chargeur(modele: modele, cle: "suivi-ip-version-\(d.id)#\(version)", charger: {
                    direct(try await modele.client!.versionsIp(d.id))
                }) { versions, _ in
                    Text(versions.last?.texte ?? "")
                }
                Text(SuiviPersonnel.messageValidationPasskey).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                Button("Valider cette version") { valider(d.id) }.buttonStyle(.bordered)
            } else {
                Button("Lire") { ouvert = d.id }.buttonStyle(.bordered)
            }
        }
        .accessibilityElement(children: .contain)
    }
}

/// Écran du module (registre).
let ecranSuiviPersonnel = EcranDeclare(.suiviPersonnel) { EcranSuiviPersonnel(modele: $0.modele) }
#endif
