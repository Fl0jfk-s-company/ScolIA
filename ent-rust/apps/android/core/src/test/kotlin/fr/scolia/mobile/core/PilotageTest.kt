package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Pilotage » (socle 47, lecture seule) : décodage, requêtes, bornes de période, phrases sans nombre pour une cellule masquée, droits. */
class PilotageTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private val annee = AnneePilotage("a1", "2026-2027", "2026-09-01", "2027-07-04", true)

    @Test
    fun bornes_des_periodes() {
        assertEquals("2026-12-01" to "2026-12-31", Pilotage.bornes("mois", annee, "2026-12-19"))
        assertEquals("2027-02-01" to "2027-02-28", Pilotage.bornes("mois", annee, "2027-02-10"))
        assertEquals("2028-02-01" to "2028-02-29", Pilotage.bornes("mois", annee.copy(dateFin = "2028-07-04"), "2028-02-10"))
        assertEquals("2026-12-19" to "2026-12-19", Pilotage.bornes("jour", annee, "2026-12-19"))
        assertEquals("2026-09-01" to "2027-07-04", Pilotage.bornes("annee", annee, "2026-12-19"))
        assertNull(Pilotage.bornes("mois", annee, "2026-08-20"))  // hors année
        assertNull(Pilotage.bornes("semaine", annee, "2026-12-19"))
        assertNull(Pilotage.bornes("jour", annee, "pas une date"))
        assertEquals(annee, Pilotage.anneeCourante(listOf(annee.copy(id = "a0", courante = false, dateDebut = "2025-09-01"), annee)))
    }

    @Test
    fun une_cellule_masquee_n_affiche_aucun_nombre() {
        val masquee = ValeurPilotage("Seconde", "masque_primaire")
        assertEquals("— (Masqué : effectif trop faible pour être diffusé)", Pilotage.phrase(masquee))
        assertEquals("Seconde : — (Masqué : effectif trop faible pour être diffusé)", Pilotage.ligne(masquee))
        assertEquals("— (Source incomplète : valeur non diffusée)", Pilotage.phrase(ValeurPilotage(null, "incomplet")))
        assertEquals("12", Pilotage.phrase(ValeurPilotage(null, "publiable", 12.0)))
        assertEquals("12,5 sur 80", Pilotage.phrase(ValeurPilotage(null, "publiable", 12.5, 80.0)))
        assertEquals("Terminale : ≈ 12 % (sur 80)", Pilotage.ligne(ValeurPilotage("Terminale", "publiable", 10.0, 80.0, 80, "≈ 12 %")))
        assertEquals("Calculé le 18/12/2026", Pilotage.calculeLe(ValeurPilotage(null, "publiable", calculeLe = "2026-12-18T22:30:00Z")))
        assertEquals("", Pilotage.calculeLe(ValeurPilotage(null, "publiable")))
    }

    @Test
    fun comparaison_sans_ecart_chiffre() {
        val sans = ComparaisonPilotage("effectifs.au_jour", listOf(ValeurPilotage(null, "publiable", 120.0)), null, emptyList())
        assertEquals(listOf("Cette période :", "120", "Même période l'an dernier :", Pilotage.NON_CALCULEE), Pilotage.lignesComparaison(sans))
        val avec = sans.copy(periodePrecedenteId = "p0", precedente = listOf(ValeurPilotage(null, "masque_primaire")))
        assertTrue(Pilotage.lignesComparaison(avec).last().startsWith("— (Masqué"))
        assertFalse(Pilotage.lignesComparaison(avec).any { it.contains("écart") })
    }

    @Test
    fun parcours_annee_periode_tableau_et_comparaison() = runTest {
        val s = FauxServeur(mapOf(
            "GET /referentiel/annees-statut" to ReponseHttp(200, """[{"id":"a1","libelle":"2026-2027","date_debut":"2026-09-01","date_fin":"2027-07-04","courante":true,"statut":"courante"}]"""),
            "POST /pilotage/periodes" to ReponseHttp(201, """{"id":"p1"}"""),
            "GET /pilotage/tableau?profil=direction&periode_id=p1" to ReponseHttp(200, """{"profil":"direction","modele_etablissement":false,"periode_id":"p1","tuiles":[
              {"code":"assiduite.taux_absenteisme_depp","libelle":"Absentéisme","largeur":1,"epinglee":false,"valeurs":null},
              {"code":"effectifs.au_jour","libelle":"Effectifs","largeur":2,"epinglee":true,"valeurs":[{"modalite_id":null,"modalite_libelle":null,"diffusion":"publiable","numerateur":120.0,"denominateur":null,"effectif_base":null,"taux":null,"fiabilite_pct":null,"calcule_le":"2026-12-18T22:30:00Z"}]}]}"""),
            "GET /pilotage/comparaison?code=effectifs.au_jour&periode_id=p1" to ReponseHttp(200, """{"code":"effectifs.au_jour","periode_id":"p1","actuelle":[{"diffusion":"publiable","numerateur":120.0,"calcule_le":"2026-12-18T22:30:00Z"}],"periode_precedente_id":null,"precedente":[]}"""),
        ))
        val c = client(s)
        val a = Pilotage.anneeCourante(c.anneesPilotage())!!
        val (d, f) = Pilotage.bornes("mois", a, "2026-12-19")!!
        assertEquals("p1", c.ouvrirPeriodePilotage(a, "mois", d, f, "k1").id)
        assertEquals("""{"annee_id":"a1","nature":"mois","debut":"2026-12-01","fin":"2026-12-31"}""", s.recues.last().corps)
        val t = c.tableauPilotage("direction", "p1")
        val tuiles = Pilotage.trier(t.tuiles)
        assertEquals(listOf("effectifs.au_jour", "assiduite.taux_absenteisme_depp"), tuiles.map { it.code })
        assertNull(tuiles[1].valeurs)
        assertEquals("120", Pilotage.ligne(tuiles[0].valeurs!!.single()))
        val cmp = c.comparaisonPilotage("effectifs.au_jour", "p1")
        assertEquals(Pilotage.NON_CALCULEE, Pilotage.lignesComparaison(cmp).last())
    }

    @Test
    fun le_pilotage_se_montre_avec_le_droit_de_lecture() {
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("pilotage.lire", "etablissement"))).contient(Pilotage.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), listOf(Droit("pilotage.parametrer", "etablissement"))).contient(Pilotage.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(Pilotage.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Pilotage.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "pilotage",
            mapOf(
                "annees" to { c -> c.anneesPilotage() },
                "periode" to { c -> c.ouvrirPeriodePilotage(AnneePilotage("a1", "2026-2027", "2026-09-01", "2027-07-04", true), "mois", "2026-12-01", "2026-12-31") },
                "tableau" to { c -> c.tableauPilotage("direction", "p1") },
                "comparaison" to { c -> c.comparaisonPilotage("effectifs.au_jour", "p1") },
            ),
        )
    }
}
