package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** « Internat : installation et bilan » (socle 41, famille) : décodage, requêtes émises, règles d'écran, droits, contrat. */
class InternatInstallationTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val creneaux = """{"campagne_id":"c1","titre":"Rentrée","lieu":"Accueil","ouverte":true,"ouverte_du":"2026-08-17","ouverte_au":"2026-08-30","creneaux":[
        {"jour":"2026-08-31","debut":"10:00:00","fin":"10:30:00","places":4,"restantes":1},
        {"jour":"2026-08-31","debut":"09:00:00","fin":"09:30:00","places":4,"restantes":2},
        {"jour":"2026-08-31","debut":"09:30:00","fin":"10:00:00","places":4,"restantes":0}]}"""

    @Test
    fun lecture_ordre_etat_et_reservation() = runTest {
        val s = FauxServeur(mapOf(
            "GET /internat/installation/famille" to ReponseHttp(200, """[
              {"eleve_id":"e1","prenom":"Léa","creneaux":$creneaux,"reservation":{"id":"r1","campagne_id":"c1","eleve_id":"e1","jour":"2026-08-31","debut":"09:00:00","fin":"09:30:00","statut":"confirmee","par_l_internat":false}},
              {"eleve_id":"e2","prenom":"Adam","creneaux":{"campagne_id":"c1","titre":"Rentrée","ouverte":false,"creneaux":[]}}]"""),
            "POST /internat/installation/reservations" to ReponseHttp(200, """{"id":"r2","campagne_id":"c1","eleve_id":"e1","jour":"2026-08-31","debut":"10:00:00","fin":"10:30:00","statut":"confirmee","par_l_internat":false,"remplace_id":"r1"}"""),
            "POST /internat/installation/reservations/r2/annuler" to ReponseHttp(200, """{"id":"r2","campagne_id":"c1","eleve_id":"e1","jour":"2026-08-31","debut":"10:00:00","fin":"10:30:00","statut":"annulee","par_l_internat":false}"""),
        ))
        val c = client(s)
        val l = InternatInstallation.trier(c.installationsFamille())
        assertEquals(listOf("e1", "e2"), l.map { it.eleveId })  // Léa (ouverte) avant Adam (fermée)
        val lea = l[0]
        val propo = InternatInstallation.proposables(lea)
        assertEquals(listOf("09:00:00", "10:00:00"), propo.map { it.debut })  // chronologique, sans le créneau complet
        assertTrue(InternatInstallation.estLeSien(lea, propo[0]))
        assertFalse(InternatInstallation.estLeSien(lea, propo[1]))
        assertEquals("Installation de Léa : Lundi 31 août, de 9 h 00 à 9 h 30.", InternatInstallation.etat(lea))
        assertEquals(InternatInstallation.FENETRE_FERMEE, InternatInstallation.etat(l[1]))
        assertTrue(InternatInstallation.proposables(l[1]).isEmpty())
        // Réserver (déplacer) : le corps ne porte que campagne, élève, jour, début.
        val saisie = ReservationInstallationSaisie("c1", "e1", "2026-08-31", "10:00:00")
        assertEquals("r2", c.reserverInstallation(saisie, "k1").id)
        assertEquals("""{"campagne_id":"c1","eleve_id":"e1","jour":"2026-08-31","debut":"10:00:00"}""", s.recues.last().corps)
        assertEquals("internat-installation-reserver:e1:2026-08-31:10:00:00", InternatInstallation.intentionReserver(saisie))
        val a = c.annulerInstallation("r2", "k2")
        assertEquals("annulee", a.statut)
        assertFalse(InternatInstallation.active(a))
    }

    @Test
    fun etats_complet_ferme_et_reserve_par_l_internat() {
        val ferme = InstallationFamille("e1", "Léa", CreneauxInstallation("c1", "Rentrée", ouverte = false))
        assertEquals(InternatInstallation.FENETRE_FERMEE, InternatInstallation.etat(ferme))
        val plein = InstallationFamille(
            "e1", "Léa",
            CreneauxInstallation("c1", "Rentrée", ouverte = true, creneaux = listOf(CreneauInstallation("2026-08-31", "09:00:00", "09:30:00", 4, 0))),
        )
        assertEquals(InternatInstallation.COMPLET, InternatInstallation.etat(plein))
        val libre = plein.copy(creneaux = plein.creneaux.copy(creneaux = listOf(CreneauInstallation("2026-08-31", "09:00:00", "09:30:00", 4, 1))))
        assertEquals("Choisissez un créneau pour l'installation de Léa.", InternatInstallation.etat(libre))
        val parInternat = libre.copy(reservation = ReservationInstallation("r", "c1", "e1", "2026-08-31", "09:00:00", "09:30:00", "confirmee", true))
        assertTrue(InternatInstallation.etat(parInternat).endsWith("(réservé par l'internat)."))
        assertEquals("Vous pourrez choisir un autre créneau si des places restent.", InternatInstallation.consequenceAnnulation(libre))
        assertEquals("Vous ne pourrez plus réserver : contactez l'internat.", InternatInstallation.consequenceAnnulation(ferme))
        assertEquals("internat-installation-reserver:e1:", InternatInstallation.familleReserver("e1"))
        val annulee = libre.copy(reservation = ReservationInstallation("r", "c1", "e1", "2026-08-31", "09:00:00", "09:30:00", "annulee"))
        assertEquals("Choisissez un créneau pour l'installation de Léa.", InternatInstallation.etat(annulee))
    }

    @Test
    fun heures_et_libelles() {
        assertEquals("9 h 05", InternatInstallation.heure("09:05:00"))
        assertEquals("14 h 30", InternatInstallation.heure("14:30"))
        assertEquals("bientôt", InternatInstallation.heure("bientôt"))
        assertEquals("25:00", InternatInstallation.heure("25:00"))
        assertEquals("de 9 h 00 à 9 h 30", InternatInstallation.plage("09:00:00", "09:30:00"))
        assertEquals("Nuits", InternatInstallation.libelleNature("nuits"))
        assertEquals("Sortie à venir", InternatInstallation.libelleNature("sortie_a_venir"))
        assertEquals("Information", InternatInstallation.libelleNature("autre"))
    }

    @Test
    fun bilans_publies_les_plus_recents_d_abord() = runTest {
        val s = FauxServeur(mapOf(
            "GET /internat/bilans/famille?eleve_id=e%201" to ReponseHttp(200, """[
              {"id":"b1","semaine_du":"2026-09-07","publie_le":"2026-09-13T17:00:00Z","lignes":[{"nature":"nuits","texte":"5 nuits sur 5."}]},
              {"id":"b2","semaine_du":"2026-09-14","publie_le":"2026-09-20T17:00:00Z","lignes":[]}]"""),
        ))
        val l = InternatInstallation.ordonnerBilans(client(s).bilansInternatFamille("e 1"))
        assertEquals(listOf("b2", "b1"), l.map { it.id })
        assertEquals("Semaine du 14/09/2026", InternatInstallation.titreBilan(l[0]))
        assertEquals("5 nuits sur 5.", l[1].lignes.single().texte)
    }

    @Test
    fun le_module_se_montre_aux_familles_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(InternatInstallation.MODULE))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(InternatInstallation.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), listOf(Droit("internat.lire", "etablissement"))).contient(InternatInstallation.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(InternatInstallation.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "internat_installation",
            mapOf(
                "installation" to { c -> c.installationsFamille() },
                "reserver" to { c -> c.reserverInstallation(ReservationInstallationSaisie("c1", "e1", "2026-08-31", "09:00:00")) },
                "annuler" to { c -> c.annulerInstallation("r1") },
                "bilans" to { c -> c.bilansInternatFamille("e1") },
            ),
        )
    }

    @Test
    fun une_cle_gardee_d_un_autre_creneau_n_est_pas_rejouee() = runTest {
        val cles = ClesIntention { "cle-" + (compteur++) }
        val a = ReservationInstallationSaisie("c1", "e1", "2026-08-31", "09:00:00")
        val b = ReservationInstallationSaisie("c1", "e1", "2026-08-31", "10:00:00")
        val famille = InternatInstallation.familleReserver("e1")
        // A : issue incertaine (réseau coupé) : la clé de A est gardée.
        runCatching { cles.executer(InternatInstallation.intentionReserver(a), famille) { throw ErreurApi.HorsLigne(null) } }
        // B réussit : les clés sœurs sont oubliées.
        cles.executer(InternatInstallation.intentionReserver(b), famille) { "ok" }
        // Revenir à A : nouvelle clé, pas la réponse périmée de la première tentative.
        val k = cles.executer(InternatInstallation.intentionReserver(a), famille) { it }
        assertEquals("cle-2", k)
    }

    private var compteur = 0
}
