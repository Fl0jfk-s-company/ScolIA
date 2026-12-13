package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.time.ZoneId
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Rencontres parents-professeurs (socle 8, S28) : décodage du JSON serveur, états des créneaux, corps et clés. */
class RencontresTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)
    private val paris = ZoneId.of("Europe/Paris")

    private val creneaux = """[{"enseignant_user_id":"p1","nom":"Mme Martin","matieres":"Mathématiques","champ_futur":1,"creneaux":[
      {"id":"c2","debut":"2026-12-18T17:15:00Z","fin":"2026-12-18T17:30:00Z","etat":"libre"},
      {"id":"c1","debut":"2026-12-18T17:00:00Z","fin":"2026-12-18T17:15:00Z","etat":"reserve_par_moi"},
      {"id":"c3","debut":"2026-12-18T17:30:00Z","fin":"2026-12-18T17:45:00Z","etat":"indisponible"},
      {"id":"c4","debut":"2026-12-18T17:45:00Z","fin":"2026-12-18T18:00:00Z","etat":"reserve_pour_cet_enfant"}]}]"""

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_RENCONTRES))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_RENCONTRES))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("rencontres.gerer", "etablissement"))).contient(MODULE_RENCONTRES))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun decode_les_rencontres_et_les_creneaux() = runTest {
        val s = FauxServeur(mapOf(
            "GET /famille/rencontres" to ReponseHttp(200, """[{"rencontre_id":"r1","titre":"Réunion de décembre","classe_libelle":"6A","eleve_id":"e1","eleve_prenom":"Léa"}]"""),
            "GET /famille/rencontres/r1/enfants/e1/creneaux" to ReponseHttp(200, creneaux),
        ))
        val r = client(s).rencontresFamille().single()
        assertEquals("Léa", r.elevePrenom)
        val e = client(s).creneauxRencontre("r1", "e1").single()
        assertEquals("Mme Martin", e.nom)
        assertEquals(4, e.creneaux.size)
    }

    @Test
    fun etats_et_tri_des_creneaux() {
        val e = Json { ignoreUnknownKeys = true }.decodeFromString(ListSerializerEns, creneaux).single()
        // L'indisponible n'est pas listé ; le reste suit l'ordre du temps.
        assertEquals(listOf("c1", "c2", "c4"), Rencontres.visibles(e).map { it.id })
        assertEquals(listOf("c1"), Rencontres.mesRendezVous(listOf(e)).map { it.second.id })
        val par = e.creneaux.associateBy { it.id }
        assertTrue(Rencontres.reserverPossible(par.getValue("c2")))
        assertFalse(Rencontres.reserverPossible(par.getValue("c1")))
        assertFalse(Rencontres.reserverPossible(par.getValue("c4")))
        assertTrue(Rencontres.annulerPossible(par.getValue("c1")))
        // Pris par l'autre responsable : ni réservable ni annulable d'ici.
        assertFalse(Rencontres.annulerPossible(par.getValue("c4")))
        assertEquals("Réservé par l'autre responsable", Rencontres.libelleEtat("reserve_pour_cet_enfant"))
    }

    @Test
    fun libelles_dans_le_fuseau_de_l_appareil() {
        val c = CreneauVu("c1", "2026-12-18T17:00:00Z", "2026-12-18T17:15:00Z", "libre")
        assertEquals("18/12/2026 à 18h00 – 18h15", Rencontres.libelleCreneau(c, paris))
        val e = EnseignantCreneaux("p1", "Mme Martin", "Maths", listOf(c))
        assertEquals("Mme Martin · 18/12/2026 à 18h00 – 18h15", Rencontres.libelleRendezVous(e, c, paris))
        assertEquals("illisible – illisible", Rencontres.libelleCreneau(CreneauVu("c", "illisible", "illisible", "libre"), paris))
    }

    @Test
    fun reserver_envoie_l_enfant_et_la_cle() = runTest {
        val s = FauxServeur(mapOf("POST /rencontres/creneaux/c2/reserver" to ReponseHttp(200,
            """{"creneau_id":"c2","rencontre_id":"r1","enseignant_user_id":"p1","enseignant_nom":"Mme Martin","debut":"2026-12-18T17:15:00Z","fin":"2026-12-18T17:30:00Z","statut":"reserve","presence":null,"eleve_prenom":"Léa"}""")))
        val r = client(s).reserverCreneau("c2", "e1", cle = "k1")
        assertEquals("Rendez-vous enregistré avec Mme Martin.", Rencontres.libelleResultat(r))
        val req = s.recues.single()
        assertEquals("k1", req.entetes["Idempotency-Key"])
        val j = Json.parseToJsonElement(req.corps!!).jsonObject
        assertEquals(setOf("eleve_id"), j.keys)
        assertEquals("e1", j["eleve_id"]!!.jsonPrimitive.content)
    }

    @Test
    fun annuler_n_envoie_aucun_motif() = runTest {
        val s = FauxServeur(mapOf("POST /rencontres/creneaux/c1/annuler" to ReponseHttp(200,
            """{"creneau_id":"c1","rencontre_id":"r1","enseignant_user_id":"p1","enseignant_nom":"Mme Martin","debut":"2026-12-18T17:00:00Z","fin":"2026-12-18T17:15:00Z","statut":"libre"}""")))
        val r = client(s).annulerCreneau("c1", cle = "k2")
        assertEquals("Rendez-vous annulé.", Rencontres.libelleResultat(r))
        assertEquals("{}", s.recues.single().corps)
    }

    @Test
    fun intentions_stables_par_creneau_et_enfant() {
        assertEquals(Rencontres.intentionReserver("c2", "e1"), Rencontres.intentionReserver("c2", "e1"))
        assertTrue(Rencontres.intentionReserver("c2", "e1") != Rencontres.intentionReserver("c2", "e2"))
        assertTrue(Rencontres.intentionReserver("c2", "e1") != Rencontres.intentionAnnuler("c2"))
    }

    private companion object {
        val ListSerializerEns = kotlinx.serialization.builtins.ListSerializer(EnseignantCreneaux.serializer())
    }
}
