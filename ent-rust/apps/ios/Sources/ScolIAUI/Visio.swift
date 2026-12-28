#if os(iOS)
import ScolIACore
import SwiftUI

// Socle 33, VI9 : « Aujourd'hui en visio ». Miroir de `Visio.kt` (app). Le serveur décide de chaque entrée ; adresse et jeton
// en mémoire seulement.

let ecranVisio = EcranDeclare(.visio) { ctx in EcranVisio(modele: ctx.modele, personnel: ctx.me.role != "eleve" && ctx.me.role != "parent") }

/// Exécute un appel et traduit session perdue et version trop ancienne ; les autres erreurs vont à `surErreur`.
@MainActor
private func tenter(_ modele: AppModele, _ surErreur: (Error) -> Void, _ bloc: () async throws -> Void) async {
    do {
        try await bloc()
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
    } catch is CancellationError {
    } catch {
        surErreur(error)
    }
}

private struct SalleNommee {
    let salle: SalleDuJour
    let libelle: String
}

struct EcranVisio: View {
    let modele: AppModele
    let personnel: Bool
    @State private var source: SourceVisio?
    @State private var version = 0
    @State private var appels: [AppelEntrant] = []
    @State private var erreur: String?
    @Environment(\.scenePhase) private var phase

    var body: some View {
        List {
            Section { Text(Visio.rappel).font(.footnote) }
            if let e = erreur { MessageErreur(texte: e) }
            if !appels.isEmpty {
                Section("On vous appelle") {
                    ForEach(appels) { a in
                        VStack(alignment: .leading) {
                            Text("\(a.appelant) · \(Individu.dateHeure(a.le))")
                            HStack {
                                Button("Répondre") { source = .decrocher(appelId: a.appelId) }.buttonStyle(.borderedProminent)
                                Button("Refuser") { Task { await refuser(a) } }.buttonStyle(.bordered)
                            }
                        }
                    }
                }
            }
            Section {
                Chargeur(modele: modele, cle: "visio-jour#\(version)", charger: { try await charger() }) { salles, recharger in
                    if salles.isEmpty { Text(Visio.aucuneSalle) }
                    ForEach(salles, id: \.salle.id) { s in
                        VStack(alignment: .leading) {
                            Text(s.libelle).font(.headline)
                            Text("\(Individu.dateHeure(s.salle.debut)) – \(Individu.dateHeure(s.salle.fin))").font(.footnote).foregroundStyle(.secondary)
                            Button(Visio.libelleEntree(s.salle.hote)) { source = .salle(contexte: s.salle.contexte, id: s.salle.contexteId) }
                                .buttonStyle(.borderedProminent)
                        }
                    }
                    Button("Actualiser") { recharger() }
                }
            }
        }
        .navigationTitle("Aujourd'hui en visio")
        .masqueSiCapture()
        .navigationDestination(item: $source) { s in
            SalleSeance(modele: modele, source: s) { source = nil }
                .onDisappear { version += 1 }
        }
        // Appels qui sonnent pour moi (personnels), relus souvent tant que l'écran est au premier plan.
        .task(id: phase == .active && source == nil) {
            guard personnel, phase == .active, source == nil else { return }
            while !Task.isCancelled {
                // Une relecture manquée se rattrape à la suivante.
                await tenter(modele, { _ in }) { appels = try await modele.client!.visioAppelsEntrants() }
                try? await Task.sleep(nanoseconds: Visio.relectureNanosecondes)
            }
        }
    }

    private func charger() async throws -> Lecture<[SalleNommee]> {
        let salles = try await modele.client!.visioDuJour()
        // Le nom de la famille attendue n'est qu'un confort : son absence ne masque pas la salle.
        var creneaux: [CreneauEnseignant] = []
        if personnel && salles.contains(where: { $0.contexte == "rdv" }) {
            creneaux = (try? await modele.client!.visioMesCreneaux()) ?? []
        }
        return Lecture(valeur: salles.map { SalleNommee(salle: $0, libelle: Visio.libelle($0, creneaux)) }, horsLigne: false, horodatage: Date())
    }

    @MainActor
    private func refuser(_ a: AppelEntrant) async {
        erreur = nil
        await tenter(modele, { erreur = $0.localizedDescription }) {
            try await modele.client!.visioRefuser(a.appelId)
            appels.removeAll { $0.appelId == a.appelId }
        }
    }
}

/// Vrai dès que l'écran de la salle est quitté ; lu par une demande d'entrée encore en route.
private final class Depart {
    var fait = false
}

/// Entrée dans une salle : salle d'attente, image et son, présents, admission par l'hôte, sortie. `fermer` revient à la liste.
struct SalleSeance: View {
    let modele: AppModele
    let source: SourceVisio
    let fermer: () -> Void
    @Environment(\.scenePhase) private var phase
    @State private var entree: EntreeSalle?
    @State private var attente = false
    @State private var session: String?
    @State private var hote = false
    @State private var participants: [ParticipantSalle] = []
    @State private var erreur: String?
    @State private var terminer = false
    @State private var demande = false
    @State private var depart = Depart()

    var body: some View {
        VStack(spacing: 0) {
            if let e = entree {
                SalleVisioHote(url: e.url, jeton: e.jeton) { fermer() }
                    .frame(minHeight: 320)
            }
            List {
                if let e = erreur { MessageErreur(texte: e) }
                if entree != nil {
                    Section("Participants") {
                        ForEach(Visio.presents(participants)) { p in Text(Visio.libelleParticipant(p)) }
                    }
                    if hote {
                        Section("Salle d'attente") {
                            let enAttente = Visio.enAttente(participants)
                            if enAttente.isEmpty { Text(Visio.personneEnAttente) }
                            ForEach(enAttente) { p in
                                VStack(alignment: .leading) {
                                    Text(Visio.libelleParticipant(p))
                                    HStack {
                                        Button("Admettre") { Task { await admettre(p, true) } }.buttonStyle(.borderedProminent)
                                        Button("Refuser") { Task { await admettre(p, false) } }.buttonStyle(.bordered)
                                    }
                                }
                            }
                        }
                        Section { Button("Terminer pour tous", role: .destructive) { terminer = true } }
                    }
                } else if attente {
                    Text(Visio.attente).accessibilityIdentifier("visio-attente")
                } else if erreur == nil {
                    Text("Connexion à la salle…")
                } else if !estAppel {
                    // Un appel ne se relance pas d'ici : cela ferait sonner les collègues une seconde fois.
                    Button("Réessayer") { Task { erreur = nil; await demander() } }
                }
            }
        }
        .navigationTitle("Visio")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .task {
            // Une seule demande par ouverture : revenir sur l'écran ne sonne pas une seconde fois.
            guard !demande else { return }
            demande = true
            await demander()
        }
        .task(id: attente && phase == .active) {
            guard attente, phase == .active else { return }
            while !Task.isCancelled && attente {
                try? await Task.sleep(nanoseconds: VisioRdv.relanceAttenteNanosecondes)
                if Task.isCancelled { return }
                await demander()
            }
        }
        .task(id: entree?.id) {
            guard entree != nil, let s = session else { return }
            while !Task.isCancelled && entree != nil {
                await relire(s)
                try? await Task.sleep(nanoseconds: Visio.relectureNanosecondes)
            }
        }
        .confirmationDialog("Terminer la séance pour tout le monde ?", isPresented: $terminer, titleVisibility: .visible) {
            Button("Terminer pour tous", role: .destructive) { Task { await finir() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Chacun sort de la salle. Rien n'est enregistré.")
        }
        // Quitter l'écran note la sortie côté serveur.
        .onDisappear {
            depart.fait = true
            if let s = session {
                session = nil
                let client = modele.client
                Task { try? await client?.visioQuitter(s) }
            }
            // Un changement d'onglet garde la pile : sans cela, on reviendrait sur une salle déjà quittée.
            fermer()
        }
    }

    private var estAppel: Bool {
        if case .appeler = source { return true }
        return false
    }

    @MainActor
    private func demander() async {
        await tenter(modele, { x in
            attente = false
            entree = nil
            erreur = Visio.messageErreur(source, x)
        }) {
            let client = modele.client!
            // La demande survit à la fermeture de l'écran : une entrée (ou un appel qui sonne) aboutie trop tard est aussitôt quittée.
            let e = try await Task { @MainActor in
                let r = try await client.visioEntrer(source)
                if let s = r.sessionId {
                    if depart.fait { try? await client.visioQuitter(s) } else { session = s }
                }
                return r
            }.value
            if depart.fait { return }
            hote = Visio.estHote(e.role)
            switch VisioRdv.issue(e) {
            case .enAttente: attente = true
            case .entree(let url, let jeton): attente = false; entree = EntreeSalle(url: url, jeton: jeton)
            case .refus(let m): attente = false; erreur = m
            }
        }
    }

    @MainActor
    private func relire(_ s: String) async {
        await tenter(modele, { x in
            if case ErreurApi.introuvable = x {
                entree = nil
                session = nil
                erreur = Visio.salleFermee
            } else if estConflit(x) {
                // L'hôte nous fait patienter : image et son coupés, on redemande l'entrée.
                entree = nil
                participants = []
                attente = true
            }
        }) {
            let etat = try await modele.client!.visioEtat(s)
            participants = etat.participants
            hote = Visio.estHote(etat.role)
        }
    }

    private func estConflit(_ e: Error) -> Bool {
        switch e as? ErreurApi {
        case .refus(409, _), .codee(409, _): return true
        default: return false
        }
    }

    @MainActor
    private func admettre(_ p: ParticipantSalle, _ oui: Bool) async {
        guard let s = session else { return }
        erreur = nil
        await tenter(modele, { erreur = $0.localizedDescription }) {
            try await modele.client!.visioAdmettre(s, personneId: p.personneId, admettre: oui)
            participants = try await modele.client!.visioEtat(s).participants
        }
    }

    @MainActor
    private func finir() async {
        guard let s = session else { return }
        await tenter(modele, { erreur = $0.localizedDescription }) {
            try await modele.client!.visioTerminer(s)
            session = nil
            fermer()
        }
    }
}
#endif
