#if os(iOS)
import ScolIACore
import SwiftUI

/// « Mon service », ouvert depuis « Mon compte » (socle 49, RH-M1) : mes compteurs (congés, heures), mes engagements et qui me
/// paie, mon état de service du mois avec la contestation d'une ligne tant que l'état n'est pas arrêté. Réservé au personnel ;
/// quelqu'un sans dossier RH (le serveur répond « introuvable ») voit un message neutre. Jamais mis en cache hors ligne.
/// Aucun montant n'est affiché.
struct EcranMonServiceRh: View {
    let modele: AppModele
    @State private var compteurs: [MonSolde]?
    @State private var engagements: [MonEngagement] = []
    @State private var etats: [MonEtatService]?
    @State private var mois = PaieMonService.premierDuMois(Date())
    @State private var sansDossier = false
    @State private var erreur: String?
    @State private var confirmation: String?
    @State private var aContester: (etat: MonEtatService, ligne: LigneEtatService)?
    @State private var objet = ""
    @State private var cle = UUID().uuidString
    @State private var occupe = false
    @State private var rechargement = 0

    var body: some View {
        List {
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if let c = confirmation { Section { Text(c).font(.footnote) } }
            if sansDossier {
                Section { Text(PaieMoi.sansDossier) }
            } else if let compteurs {
                Section("Mes compteurs") {
                    if compteurs.isEmpty { Text(PaieMonService.aucunCompteur).font(.footnote) }
                    ForEach(Array(compteurs.enumerated()), id: \.offset) { _, s in
                        Ligne(titre: s.libelle, detail: nil, droite: PaieMonService.phraseSolde(s))
                    }
                }
                Section("Mes engagements") {
                    if engagements.isEmpty { Text(PaieMonService.aucunEngagement).font(.footnote) }
                    ForEach(Array(engagements.enumerated()), id: \.offset) { _, g in
                        Ligne(titre: PaieMonService.libelleNature(g.natureEngagement),
                              detail: "\(PaieMonService.phrasePeriode(g)) · \(PaieMonService.phraseEngagement(g))",
                              droite: g.confirme ? "Confirmé" : "À confirmer")
                    }
                }
                Section("Mon état de service · \(PaieMonService.moisEnLettres(mois))") {
                    Button("Mois précédent") { mois = PaieMonService.moisPrecedent(mois) }
                    Button("Mois suivant") { mois = PaieMonService.moisSuivant(mois) }
                    if let etats {
                        if etats.isEmpty { Text(PaieMonService.aucunEtat).font(.footnote) }
                        ForEach(etats) { e in
                            Text(PaieMonService.libelleEtat(e.etat)).font(.subheadline)
                            if !PaieMonService.contestable(e) { Text(PaieMonService.etatFige).font(.footnote) }
                            ForEach(e.lignes) { l in
                                let ligne = Ligne(titre: PaieMonService.phraseLigne(l), detail: nil, droite: nil)
                                if PaieMonService.contestable(e) {
                                    Button { aContester = (e, l); cle = UUID().uuidString } label: { ligne }
                                        .accessibilityHint("Contester cette ligne")
                                } else {
                                    ligne
                                }
                            }
                        }
                    } else {
                        ProgressView().accessibilityLabel("Chargement")
                    }
                }
            } else {
                ProgressView().accessibilityLabel("Chargement")
            }
        }
        .navigationTitle("Mon service")
        .task { @MainActor in await chargerBase() }
        .task(id: "\(mois)#\(rechargement)") { @MainActor in await chargerEtat() }
        .sheet(isPresented: Binding(get: { aContester != nil }, set: { if !$0 { aContester = nil } })) {
            NavigationStack {
                Form {
                    if let c = aContester {
                        Section(PaieMonService.phraseLigne(c.ligne)) {
                            Text(PaieMonService.aideContestation).font(.footnote)
                            TextField("Ce qui ne va pas", text: $objet, axis: .vertical)
                                .lineLimit(2...6)
                        }
                        Section {
                            Button("Envoyer la contestation") { Task { await envoyer(c.etat, c.ligne) } }
                                .disabled(!PaieMonService.objetValide(objet) || occupe)
                        }
                    }
                }
                .navigationTitle("Contester")
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Renoncer") { aContester = nil; objet = "" } } }
            }
        }
    }

    @MainActor
    private func chargerBase() async {
        guard let client = modele.client else { return }
        do {
            let s = try await client.paieMesCompteurs()
            engagements = try await client.paieMesEngagements()
            compteurs = s
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
            erreur = m
        } catch ErreurApi.introuvable, ErreurApi.interdit {
            sansDossier = true
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func chargerEtat() async {
        guard let client = modele.client, !sansDossier else { return }
        etats = nil
        aContester = nil
        objet = ""
        do {
            etats = try await client.paieMonEtatService(mois)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.introuvable, ErreurApi.interdit {
            etats = []
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            etats = [] // l'erreur s'affiche ; pas de rond de chargement perpétuel
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func envoyer(_ e: MonEtatService, _ l: LigneEtatService) async {
        guard let client = modele.client else { return }
        occupe = true
        defer { occupe = false }
        do {
            _ = try await client.paieContesterEtat(e.etatId, ligne: l.id, objet: objet, cle: cle)
            aContester = nil
            objet = ""
            cle = UUID().uuidString
            erreur = nil
            confirmation = PaieMonService.contestationEnvoyee
            rechargement += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            erreur = error.localizedDescription
        }
    }
}
#endif
