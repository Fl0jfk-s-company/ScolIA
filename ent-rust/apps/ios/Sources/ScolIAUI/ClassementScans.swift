#if os(iOS)
import ScolIACore
import SwiftUI
import UniformTypeIdentifiers

// Documents (socle 7, L5 D11) : classer des scans dans les dossiers d'élèves. La « file à classer » est la sélection de la personne sur
// son appareil (le serveur n'a pas de file). L'élève est proposé d'après le nom du fichier, la personne vérifie, confirme, puis chaque
// dépôt passe par la route du dossier (`POST /eleves/{id}/documents`) : le serveur relit droit, portée, type réel et antivirus.
// Rien n'est gardé hors ligne ; ni conservation ni élimination ici. Contenu masqué pendant une recopie d'écran.

let ecranClassementScans = EcranDeclare(.classementScans) { EcranClassementScans(modele: $0.modele) }

private struct LigneScan: Identifiable {
    let id: Int
    let url: URL
    let nom: String
    let type: String?
    var eleve: EleveLigne?
    var propose = false
    var erreur: String?
    var rangee = false
    var refus: String?

    var prete: Bool { !rangee && erreur == nil && eleve != nil }
}

struct EcranClassementScans: View {
    let modele: AppModele
    @State private var lignes: [LigneScan] = []
    @State private var intitule = ClassementScans.titreDefaut
    @State private var tiroir = ClassementScans.tiroirs[0].code
    @State private var importer = false
    @State private var message: String?
    @State private var erreur: String?
    @State private var envoi = false
    @State private var confirmer = false
    @State private var choix: LigneScan?

    var body: some View {
        List {
            Section {
                Text("Choisissez vos fichiers numérisés : l'élève est proposé d'après le nom du fichier. Vérifiez, puis rangez dans les dossiers.").font(.footnote)
                TextField("Intitulé des pièces", text: $intitule)
                Picker("Tiroir du dossier", selection: $tiroir) {
                    ForEach(ClassementScans.tiroirs, id: \.code) { Text($0.libelle).tag($0.code) }
                }
                Button("Choisir des fichiers (PDF, JPEG, PNG)") { importer = true }
                    .buttonStyle(.borderless)
                    .disabled(envoi || lignes.filter { !$0.rangee }.count >= ClassementScans.fichiersMax)
                if let message { Text(message).font(.footnote) }
                if let erreur { MessageErreur(texte: erreur) }
            }
            if !lignes.isEmpty {
                Section("Fichiers à ranger") {
                    ForEach(lignes) { l in
                        VStack(alignment: .leading, spacing: 6) {
                            Text(l.nom).font(.headline)
                            Text(detail(l)).font(.footnote).foregroundStyle(l.erreur != nil || l.refus != nil ? Color.red : Color.secondary)
                            if !l.rangee {
                                HStack {
                                    if l.erreur == nil {
                                        Button(l.eleve == nil ? "Choisir l'élève" : "Changer d'élève") { choix = l }
                                            .buttonStyle(.borderless)
                                    }
                                    Spacer()
                                    Button("Retirer de la liste", role: .destructive) { lignes.removeAll { $0.id == l.id } }
                                        .buttonStyle(.borderless)
                                }
                                .disabled(envoi)
                            }
                        }
                    }
                    Button("Ranger dans les dossiers") { erreur = nil; confirmer = true }
                        .buttonStyle(.borderless)
                        .disabled(envoi || !lignes.contains { $0.prete })
                }
            }
        }
        .navigationTitle("Classer des scans")
        .masqueSiCapture()
        .fileImporter(isPresented: $importer, allowedContentTypes: [.pdf, .jpeg, .png], allowsMultipleSelection: true) { resultat in
            if case .success(let urls) = resultat { ajouter(urls) }
        }
        .confirmationDialog(ClassementScans.phraseConfirmation(lignes.filter(\.prete).count) + " Un dépôt est tracé au dossier de l'élève.", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Ranger") { ranger() }
        }
        .sheet(item: $choix) { l in
            ChoixEleveScan(modele: modele, fichier: l.nom) { e in
                if let i = lignes.firstIndex(where: { $0.id == l.id }) {
                    lignes[i].eleve = e
                    lignes[i].propose = false
                    lignes[i].refus = nil
                }
                choix = nil
            }
        }
    }

    private func detail(_ l: LigneScan) -> String {
        let etat = l.rangee ? ClassementScans.rapportDepose : (l.refus.map { "Refusé : \($0)" } ?? ClassementScans.etat(eleve: l.eleve, propose: l.propose, erreur: l.erreur))
        guard let e = l.eleve else { return etat }
        return "\(ClassementScans.nomComplet(e))\(e.classe.map { " (\($0))" } ?? "") — \(etat)"
    }

    private func ajouter(_ urls: [URL]) {
        let place = max(0, ClassementScans.fichiersMax - lignes.filter { !$0.rangee }.count)
        message = urls.count > place ? "Seuls \(ClassementScans.fichiersMax) fichiers au plus sont pris à la fois." : nil
        var nouvelles: [LigneScan] = []
        var suivant = (lignes.map(\.id).max() ?? 0) + 1
        for u in urls.prefix(place) {
            let acces = u.startAccessingSecurityScopedResource()
            defer { if acces { u.stopAccessingSecurityScopedResource() } }
            let taille = (try? u.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 1
            let type = ClassementScans.typeMime(u.lastPathComponent)
            nouvelles.append(LigneScan(id: suivant, url: u, nom: u.lastPathComponent, type: type, erreur: ClassementScans.erreurFichier(type: type, octets: taille)))
            suivant += 1
        }
        lignes += nouvelles
        // Proposition de l'élève d'après le nom du fichier : une recherche par mot, un seul candidat reconnu ou aucun.
        for l in nouvelles where l.erreur == nil {
            Task {
                guard let candidats = try? await modele.client!.candidatsScan(l.nom), let trouve = ClassementScans.proposer(l.nom, parmi: candidats) else { return }
                if let i = lignes.firstIndex(where: { $0.id == l.id }), lignes[i].eleve == nil {
                    lignes[i].eleve = trouve
                    lignes[i].propose = true
                }
            }
        }
    }

    private func ranger() {
        envoi = true
        erreur = nil
        let intituleChoisi = intitule, tiroirChoisi = tiroir
        let aRanger = lignes.filter(\.prete)
        Task {
            var ok = 0, ko = 0
            for l in aRanger {
                guard let eleve = l.eleve, let type = l.type else { continue }
                let acces = l.url.startAccessingSecurityScopedResource()
                let octets = try? Data(contentsOf: l.url)
                if acces { l.url.stopAccessingSecurityScopedResource() }
                let refus = octets.flatMap { ClassementScans.erreurFichier(type: type, octets: $0.count) }
                guard let octets, refus == nil else {
                    marquer(l.id) { $0.refus = refus ?? "fichier illisible" }
                    ko += 1
                    continue
                }
                do {
                    let corps = ClassementScans.corps(intitule: intituleChoisi, fichier: l.nom, tiroir: tiroirChoisi, type: type, octets: octets)
                    _ = try await modele.cles.executer(ClassementScans.intention(eleveId: eleve.id, fichier: l.nom, empreinte: octets.hashValue, tiroir: tiroirChoisi)) { (k: String) async throws -> PieceRangee in
                        try await modele.client!.rangerScan(eleve.id, corps, cle: k)
                    }
                    marquer(l.id) { $0.rangee = true; $0.refus = nil }
                    ok += 1
                } catch ErreurApi.nonAuthentifie {
                    modele.sessionPerdue()
                    envoi = false
                    return
                } catch ErreurApi.appliTropAncienne(let m) {
                    modele.miseAJourRequise = m
                    envoi = false
                    return
                } catch is CancellationError {
                    envoi = false
                    return
                } catch ErreurApi.horsLigne {
                    marquer(l.id) { $0.refus = ClassementScans.coupure }
                    ko += 1
                } catch ErreurApi.interdit {
                    marquer(l.id) { $0.refus = "vous ne pouvez pas déposer dans ce dossier" }
                    ko += 1
                } catch {
                    marquer(l.id) { $0.refus = error.localizedDescription }
                    ko += 1
                }
            }
            message = ClassementScans.phraseBilan(rangees: ok, refusees: ko)
            envoi = false
        }
    }

    private func marquer(_ id: Int, _ f: (inout LigneScan) -> Void) {
        if let i = lignes.firstIndex(where: { $0.id == id }) { f(&lignes[i]) }
    }
}

/// Recherche d'un élève par nom (au moins deux caractères) : la liste est celle de ma portée, le serveur juge.
private struct ChoixEleveScan: View {
    let modele: AppModele
    let fichier: String
    let choisir: (EleveLigne) -> Void
    @Environment(\.dismiss) private var fermer
    @State private var terme = ""
    @State private var resultats: [EleveLigne] = []
    @State private var indispo: String?

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Text(fichier).font(.footnote)
                    TextField("Nom ou prénom (2 lettres au moins)", text: $terme)
                    if let indispo { Text(indispo) }
                }
                Section {
                    ForEach(resultats) { e in
                        Button("\(ClassementScans.nomComplet(e))\(e.classe.map { " (\($0))" } ?? "")") { choisir(e) }
                            .buttonStyle(.borderless)
                    }
                }
            }
            .navigationTitle("Choisir l'élève")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer") { fermer() } } }
            .task { if terme.isEmpty { terme = ClassementScans.termesDeRecherche(fichier).first ?? "" } }
            .task(id: terme) {
                indispo = nil
                guard FicheEleve.termeRecevable(terme), !terme.trimmingCharacters(in: .whitespaces).isEmpty else { resultats = []; return }
                do {
                    resultats = try await modele.client!.listerEleves(terme).eleves
                } catch ErreurApi.nonAuthentifie {
                    modele.sessionPerdue()
                } catch is CancellationError {
                } catch {
                    resultats = []
                    indispo = "La recherche n'a pas pu aboutir."
                }
            }
        }
    }
}
#endif
