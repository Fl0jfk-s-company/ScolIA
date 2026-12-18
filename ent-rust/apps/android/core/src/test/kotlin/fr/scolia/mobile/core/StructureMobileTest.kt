package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Structure sur mobile (socle 5) : JSON tel que le serveur le sérialise, requêtes, regroupement des jours de fermeture. */
class StructureMobileTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private val fr = { j: String -> j.split('-').reversed().joinToString("/") }

    @Test
    fun mes_enseignements_decode_la_reponse_du_serveur() = runTest {
        val s = FauxServeur(mapOf("GET /referentiel/mes-enseignements?jour=2026-12-11" to ReponseHttp(200,
            """[{"service_id":"s1","nature":"groupe","classe_id":"c1","groupe_id":"g1","cible_code":"4B-ALL","classe_code":"4B","matiere_id":"m1",
                "matiere_libelle":"Allemand","effectif":12,"professeur_principal":false,"libelle":"Allemand · 4B-ALL (groupe)","cours_id":null,"champ_futur":1},
               {"service_id":"s2","nature":"classe","cible_code":"4B","classe_code":"4B","matiere_libelle":"Maths","effectif":1,"professeur_principal":true,"libelle":""}]""")))
        val l = client(s).mesEnseignements("2026-12-11")
        assertEquals("Allemand · 4B-ALL (groupe)", StructureMobile.titre(l[0]))
        assertEquals("Groupe — 12 élèves", StructureMobile.detail(l[0]))
        assertEquals("Maths · 4B", StructureMobile.titre(l[1]), "libellé reconstruit s'il est vide")
        assertEquals("Classe entière — 1 élève — professeur principal", StructureMobile.detail(l[1]))
    }

    @Test
    fun le_calendrier_regroupe_les_jours_consecutifs() = runTest {
        val s = FauxServeur(mapOf("GET /referentiel/calendrier?du=2026-12-11&au=2027-04-10" to ReponseHttp(200,
            """[{"jour":"2026-12-19","kind":"vacances","libelle":"Vacances de Noël","origine":"vacances"},
                {"jour":"2026-12-20","kind":"vacances","libelle":"Vacances de Noël","origine":"vacances"},
                {"jour":"2026-12-21","kind":"vacances","libelle":"Vacances de Noël","origine":"vacances"},
                {"jour":"2027-01-15","kind":"banalise","libelle":"Journée pédagogique","site_id":null,"origine":"jour"},
                {"jour":"2026-12-25","kind":"ferie","libelle":"Noël","origine":"jour"},
                {"jour":"jour-invalide","kind":"ferie","libelle":"x"}]""")))
        val p = StructureMobile.periodes(client(s).calendrierEtablissement("2026-12-11", "2027-04-10"))
        assertEquals(listOf("Vacances de Noël", "Noël", "Journée pédagogique"), p.map { it.libelle })
        assertEquals("du 19/12/2026 au 21/12/2026", StructureMobile.quand(p[0], fr))
        assertEquals("25/12/2026", StructureMobile.quand(p[1], fr))
        assertEquals("Jour férié", StructureMobile.libelleKind("ferie"))
        assertEquals("inconnu", StructureMobile.libelleKind("inconnu"))
    }

    @Test
    fun deux_jours_de_libelles_differents_ne_fusionnent_pas() {
        val p = StructureMobile.periodes(listOf(
            JourCalendrier("2027-02-01", "ferme", "Neige"),
            JourCalendrier("2027-02-02", "ferme", "Travaux"),
        ))
        assertEquals(2, p.size)
    }

    @Test
    fun le_module_est_propose_a_qui_enseigne_seulement() {
        fun me(role: String) = Me("u1", "x@lpnb.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
        val prof = listOf(Droit("absences.lire", "mes_classes"))
        assertTrue(Capacites.espacePour(me("prof"), prof).contient(Module.MES_CLASSES))
        assertFalse(Capacites.espacePour(me("direction"), listOf(Droit("absences.lire", "etablissement"))).contient(Module.MES_CLASSES))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Module.MES_CLASSES))
    }
}
