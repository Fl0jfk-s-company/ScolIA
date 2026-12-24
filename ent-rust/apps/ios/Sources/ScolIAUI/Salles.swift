#if os(iOS)
import ScolIACore
import SwiftUI

private func frais<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func formater(_ d: Date, _ format: String) -> String {
    let f = DateFormatter()
    f.calendar = Calendar(identifier: .iso8601)
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = format
    return f.string(from: d)
}

private struct BaseSalles { let salles: [Salle]; let contexte: ContexteSalles }

/// Salles (personnel), miroir de `Salles.kt` : planning du jour, réservation (une date ou chaque semaine, pour soi ou un
/// collègue), mes réservations à déplacer ou annuler. Grille de la semaine, règles et validation sur le web.
struct EcranSalles: View {
    let modele: AppModele
    @State private var saisie = SaisieSalle()
    @State private var jour = Date()
    @State private var debut = Date()
    @State private var fin = Date().addingTimeInterval(3600)
    @State private var jusquau = Date().addingTimeInterval(14 * 86400)
    @State private var deplacee: ReservationSalle?
    @State private var serie = false
    @State private var partielle: DemandeSalle?
    @State private var message: String?
    @State private var erreur: String?
    @State private var envoi = false
    @State private var version = 0

    var body: some View {
        List {
            Section(deplacee == nil ? "Réserver" : "Déplacer") {
                Chargeur(modele: modele, cle: "salles-base", charger: {
                    let salles = try await modele.client!.salles()
                    let contexte = try await modele.client!.contexteSalles()
                    return frais(BaseSalles(salles: salles, contexte: contexte))
                }) { base, _ in
                    Picker("Salle", selection: $saisie.salleId) {
                        Text("À choisir").tag(String?.none)
                        ForEach(base.salles.filter { $0.mode != "jamais" }) { s in
                            Text(s.libelle + (s.mode == "sur_validation" ? " (sur validation)" : "")).tag(String?.some(s.salleId))
                        }
                    }
                    if deplacee == nil && base.contexte.peutReserverPourCollegue {
                        Picker("Pour", selection: $saisie.pourUserId) {
                            Text("Moi").tag(String?.none)
                            ForEach(base.contexte.collegues) { c in Text(c.nom).tag(String?.some(c.userId)) }
                        }
                    }
                }
                DatePicker("Jour", selection: $jour, displayedComponents: .date)
                DatePicker("De", selection: $debut, displayedComponents: .hourAndMinute)
                DatePicker("À", selection: $fin, displayedComponents: .hourAndMinute)
                TextField("Objet", text: $saisie.intitule)
                if deplacee == nil {
                    TextField("Classe (facultatif)", text: $saisie.classe)
                    Picker("Répéter", selection: $saisie.semaines) {
                        Text("Une seule fois").tag(0)
                        Text("Chaque semaine").tag(1)
                        Text("Toutes les deux semaines").tag(2)
                    }
                    if saisie.semaines > 0 { DatePicker("Jusqu'au", selection: $jusquau, displayedComponents: .date) }
                }
                if let e = erreur { MessageErreur(texte: e) }
                if let m = message { Text(m) }
                Button(deplacee == nil ? "Réserver" : "Enregistrer le déplacement") { valider() }.disabled(envoi)
                if let d = partielle {
                    Button("Réserver les dates libres") { partielle = nil; reserver(d) }.disabled(envoi)
                }
                if deplacee != nil { Button("Abandonner le déplacement") { deplacee = nil } }
            }
            if let id = saisie.salleId {
                Section("Planning du jour") {
                    Chargeur(modele: modele, cle: "planning-\(id)-\(formater(jour, "yyyy-MM-dd"))-\(version)", charger: {
                        frais(try await modele.client!.planningSalle(id, jour: formater(jour, "yyyy-MM-dd")))
                    }) { planning, _ in
                        let lignes = SallesMobile.lignes(planning)
                        if lignes.isEmpty { Text("Salle libre toute la journée.") }
                        ForEach(Array(lignes.enumerated()), id: \.offset) { _, l in Ligne(titre: l.titre, detail: l.heures) }
                    }
                }
            }
            Section("Mes réservations") {
                Chargeur(modele: modele, cle: "mes-reservations-\(version)", charger: {
                    let du = formater(Date(), "yyyy-MM-dd")
                    let au = formater(Date().addingTimeInterval(90 * 86400), "yyyy-MM-dd")
                    return frais(try await modele.client!.mesReservations(du: du, au: au))
                }) { miennes, _ in
                    if miennes.isEmpty { Text("Aucune réservation à venir.") }
                    ForEach(miennes) { r in
                        Ligne(titre: "\(r.salleLibelle) · \(r.intitule)", detail: SallesMobile.quand(r), droite: SallesMobile.libelleStatut(r.statut))
                        if r.modifiable {
                            Menu("Actions") {
                                Button("Déplacer") { reprendre(r, toute: false) }
                                Button("Annuler", role: .destructive) { annuler(r, toute: false) }
                                if r.serieId != nil {
                                    Button("Déplacer toute la série") { reprendre(r, toute: true) }
                                    Button("Annuler la série", role: .destructive) { annuler(r, toute: true) }
                                }
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Salles")
        .masqueSiCapture()
    }

    private func saisieComplete() -> SaisieSalle {
        var s = saisie
        s.jour = formater(jour, "yyyy-MM-dd")
        s.debut = formater(debut, "HH:mm")
        s.fin = formater(fin, "HH:mm")
        s.jusquau = formater(jusquau, "yyyy-MM-dd")
        if deplacee != nil { s.semaines = 0 }
        return s
    }

    private func valider() {
        let s = saisieComplete()
        erreur = SallesMobile.erreur(s)
        guard erreur == nil else { return }
        partielle = nil
        guard let ancienne = deplacee else { reserver(SallesMobile.demande(s)); return }
        let d = SallesMobile.deplacement(s, serie: serie)
        lancer("salle-deplacer:\(ancienne.id):\(d)", famille: "salle-deplacer:\(ancienne.id):") { k in
            let r = try await modele.client!.deplacerReservation(ancienne.id, d, cle: k)
            if r.ecrit { deplacee = nil }
            return SallesMobile.resume(r, deplacement: true)
        }
    }

    private func reserver(_ d: DemandeSalle) {
        lancer("salle:\(d)", famille: "salle:") { k in
            let r = try await modele.client!.reserverSalle(d, cle: k)
            if SallesMobile.datesLibres(r) > 0 {
                var p = d
                p.confirmerPartiel = true
                partielle = p
            }
            return SallesMobile.resume(r)
        }
    }

    private func annuler(_ r: ReservationSalle, toute: Bool) {
        lancer("salle-annuler:\(r.id):\(toute)", famille: "salle-annuler:\(r.id):") { k in
            try await modele.client!.annulerReservation(r.id, serie: toute, cle: k)
            return toute ? "Série annulée." : "Réservation annulée."
        }
    }

    private func reprendre(_ r: ReservationSalle, toute: Bool) {
        deplacee = r
        serie = toute
        saisie.salleId = r.salleId
        saisie.intitule = r.intitule
        let f = DateFormatter()
        f.calendar = Calendar(identifier: .iso8601)
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd HH:mm"
        if let d = f.date(from: "\(r.jour) \(r.heureDebut.prefix(5))") { jour = d; debut = d }
        if let d = f.date(from: "\(r.jour) \(r.heureFin.prefix(5))") { fin = d }
        message = toute ? "Déplacement de toute la série à venir." : nil
    }

    private func lancer(_ intention: String, famille: String, _ appel: @escaping @MainActor (String) async throws -> String) {
        erreur = nil
        message = nil
        envoi = true
        Task { @MainActor in
            defer { envoi = false }
            do {
                message = try await modele.cles.executer(intention, famille: famille) { k in try await appel(k) }
                version += 1
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
