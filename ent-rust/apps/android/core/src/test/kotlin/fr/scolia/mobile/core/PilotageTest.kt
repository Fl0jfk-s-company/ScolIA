package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Pilotage » (socle 47, lecture seule) : décodage, requêtes, période du jour, phrases sans nombre pour une cellule masquée, droits. */
class PilotageTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private val periodes = listOf(
        PeriodePilotage("pj", "jour", "2026-12-19", "2026-12-19"),
        PeriodePilotage("pm", "mois", "2026-12-01", "2026-12-31"),
        PeriodePilotage("pm0", "mois", "2026-11-01", "2026-11-30"),
        PeriodePilotage("pa", "annee", "2026-09-01", "2027-07-04"),
        PeriodePilotage("pa0", "annee", "2025-09-01", "2026-07-04"),
    )

    @Test
    fun periode_du_jour() {
        assertEquals("pj", Pilotage.periodeDuJour(periodes, "jour", "2026-12-19")?.id)
        assertEquals("pm", Pilotage.periodeDuJour(periodes, "mois", "2026-12-19")?.id)
        assertEquals("pm0", Pilotage.periodeDuJour(periodes, "mois", "2026-11-30")?.id)  // bornes comprises
        assertEquals("pa", Pilotage.periodeDuJour(periodes, "annee", "2026-12-19")?.id)
        assertNull(Pilotage.periodeDuJour(periodes, "jour", "2026-12-20"))  // aucune période inventée
        assertNull(Pilotage.periodeDuJour(periodes, "semaine", "2026-12-19"))
        assertNull(Pilotage.periodeDuJour(periodes, "mois", "pas une date"))
        assertNull(Pilotage.periodeDuJour(emptyList(), "mois", "2026-12-19"))
        // Deux années qui se touchent : la plus récente par début l'emporte.
        val voisines = listOf(PeriodePilotage("v0", "annee", "2025-09-01", "2026-09-01"), PeriodePilotage("v1", "annee", "2026-09-01", "2027-07-04"))
        assertEquals("v1", Pilotage.periodeDuJour(voisines, "annee", "2026-09-01")?.id)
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
    fun une_alerte_se_lit_en_une_ligne() {
        val a = AlertePilotage("1", "assiduite.taux_absence", "au_dessus", 8.0, 9.5, "ouverte")
        assertEquals("Absences : 9,5, au-dessus de 8 (à traiter)", Pilotage.ligneAlerte(a, "Absences"))
        assertEquals("assiduite.taux_absence : 9,5, au-dessus de 8 (close)", Pilotage.ligneAlerte(a.copy(etat = "close"), null))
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
    fun parcours_periode_tableau_et_comparaison() = runTest {
        val s = FauxServeur(mapOf(
            "GET /pilotage/periodes?nature=mois" to ReponseHttp(200, """[{"id":"p1","annee_id":"a1","nature":"mois","debut":"2026-12-01","fin":"2026-12-31"},{"id":"p0","annee_id":"a1","nature":"mois","debut":"2026-11-01","fin":"2026-11-30"}]"""),
            "GET /pilotage/tableau?profil=direction&periode_id=p1" to ReponseHttp(200, """{"profil":"direction","modele_etablissement":false,"periode_id":"p1","tuiles":[
              {"code":"assiduite.taux_absenteisme_depp","libelle":"Absentéisme","largeur":1,"epinglee":false,"valeurs":null},
              {"code":"effectifs.au_jour","libelle":"Effectifs","largeur":2,"epinglee":true,"valeurs":[{"modalite_id":null,"modalite_libelle":null,"diffusion":"publiable","numerateur":120.0,"denominateur":null,"effectif_base":null,"taux":null,"fiabilite_pct":null,"calcule_le":"2026-12-18T22:30:00Z"}]}]}"""),
            "GET /pilotage/comparaison?code=effectifs.au_jour&periode_id=p1" to ReponseHttp(200, """{"code":"effectifs.au_jour","periode_id":"p1","actuelle":[{"diffusion":"publiable","numerateur":120.0,"calcule_le":"2026-12-18T22:30:00Z"}],"periode_precedente_id":null,"precedente":[]}"""),
        ))
        val c = client(s)
        val p = Pilotage.periodeDuJour(c.periodesPilotage("mois"), "mois", "2026-12-19")!!
        assertEquals("p1", p.id)
        assertTrue(s.recues.all { it.methode == "GET" })  // la lecture ne crée jamais de période
        val t = c.tableauPilotage("direction", p.id)
        val tuiles = Pilotage.trier(t.tuiles)
        assertEquals(listOf("effectifs.au_jour", "assiduite.taux_absenteisme_depp"), tuiles.map { it.code })
        assertNull(tuiles[1].valeurs)
        assertEquals("120", Pilotage.ligne(tuiles[0].valeurs!!.single()))
        val cmp = c.comparaisonPilotage("effectifs.au_jour", p.id)
        assertEquals(Pilotage.NON_CALCULEE, Pilotage.lignesComparaison(cmp).last())
    }

    @Test
    fun seuls_les_profils_permis_sont_proposes() {
        val p = Pilotage.profilsProposes(listOf("cpe", "dpo", "inconnu"))
        assertEquals(listOf("cpe", "dpo"), p.map { it.first })
        assertEquals("cpe", Pilotage.profilAffiche("direction", p))
        assertEquals("dpo", Pilotage.profilAffiche("dpo", p))
        assertNull(Pilotage.profilAffiche("direction", emptyList()))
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
                "periodes" to { c -> c.periodesPilotage("mois") },
                "profils" to { c -> c.profilsPilotage() },
                "tableau" to { c -> c.tableauPilotage("direction", "p1") },
                "comparaison" to { c -> c.comparaisonPilotage("effectifs.au_jour", "p1") },
            ),
        )
    }
}
