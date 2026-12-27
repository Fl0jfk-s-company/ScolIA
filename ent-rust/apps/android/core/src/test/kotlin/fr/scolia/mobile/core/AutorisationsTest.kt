package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.time.ZoneId
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Autorisations de la famille (socle 18, accords) : décodage du JSON serveur, règles de choix, corps et clés. */
class AutorisationsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)
    private val paris = ZoneId.of("Europe/Paris")

    private val mes = """[{"eleve_id":"e1","prenom":"Léa","accords":[
      {"objet_code":"droit_image","libelle":"Droit à l'image","nature":"consentement","version_courante":3,"texte":"Photos sur le site.","texte_provisoire":false,"qualite":"titulaire","champ_futur":1,
       "usages":[{"code":"site","libelle":"Site de l'établissement","ma_decision":true,"decide_le":"2026-12-01T10:00:00Z","a_renouveler":false,"preuve":null},
                 {"code":"presse","libelle":"Presse locale","ma_decision":false,"decide_le":"2026-12-01T10:00:00Z","a_renouveler":false},
                 {"code":"reseaux","libelle":"Réseaux sociaux","ma_decision":null,"decide_le":null,"a_renouveler":false},
                 {"code":"video","libelle":"Vidéo","ma_decision":true,"decide_le":"2026-12-01T10:00:00Z","a_renouveler":true}]}]}]"""

    private fun accord() = Json { ignoreUnknownKeys = true }.decodeFromString(ListSerializer(MesAccordsSujet.serializer()), mes)[0].accords[0]

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(Module.AUTORISATIONS))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(Module.AUTORISATIONS))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("autorisations.gerer", "etablissement"))).contient(Module.AUTORISATIONS))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun decode_mes_accords() = runTest {
        val s = FauxServeur(mapOf("GET /accords/mes" to ReponseHttp(200, mes)))
        val l = client(s).mesAccords()
        assertEquals("Léa", l[0].prenom)
        assertEquals(4, l[0].accords[0].usages.size)
        assertEquals(2, Autorisations.aDecider(l), "réseaux (jamais décidé) et vidéo (à renouveler) attendent une décision")
    }

    @Test
    fun choix_initial_complet_et_modifie() {
        val a = accord()
        // Départ : mes décisions connues ; jamais décidé et à renouveler restent sans choix.
        assertEquals(mapOf("site" to true, "presse" to false), Autorisations.choixInitial(a))
        assertFalse(Autorisations.complet(a, Autorisations.choixInitial(a)))
        val tout = Autorisations.choixInitial(a) + mapOf("reseaux" to false, "video" to true)
        assertTrue(Autorisations.complet(a, tout))
        assertTrue(Autorisations.modifie(a, tout), "réseaux jamais décidé, vidéo à renouveler")
        assertFalse(Autorisations.complet(a.copy(usages = emptyList()), emptyMap()))
        val stable = a.copy(usages = a.usages.take(2))
        assertFalse(Autorisations.modifie(stable, Autorisations.choixInitial(stable)))
        assertTrue(Autorisations.modifie(stable, mapOf("site" to false, "presse" to false)))
    }

    @Test
    fun libelles_et_retrait() {
        val u = accord().usages
        assertEquals("Accordé le 01/12/2026", Autorisations.libelleUsage(u[0], paris))
        assertEquals("Refusé le 01/12/2026", Autorisations.libelleUsage(u[1], paris))
        assertEquals("À décider", Autorisations.libelleUsage(u[2], paris))
        assertEquals("À renouveler", Autorisations.libelleUsage(u[3], paris))
        assertTrue(Autorisations.retraitPossible(accord()))
        assertFalse(Autorisations.retraitPossible(accord().copy(usages = u.subList(1, 3))))
    }

    @Test
    fun decider_envoie_les_choix_et_la_cle() = runTest {
        val s = FauxServeur(mapOf("POST /accords/decider" to ReponseHttp(200, """{"decision_id":"d1","decision":"partielle","qualite":"titulaire","version":3,"usages":[["site",true]]}""")))
        val choix = mapOf("site" to true, "presse" to false, "reseaux" to false, "video" to true)
        val corps = Autorisations.corps(accord(), "e1", choix)
        val r = client(s).deciderAccord(corps, cle = "k1")
        assertEquals("d1", r.decisionId)
        val req = s.recues.single()
        assertEquals("k1", req.entetes["Idempotency-Key"])
        val j = Json.parseToJsonElement(req.corps!!).jsonObject
        assertEquals("droit_image", j["objet_code"]!!.jsonPrimitive.content)
        assertEquals("e1", j["eleve_id"]!!.jsonPrimitive.content)
        assertEquals(listOf("site", "presse", "reseaux", "video"), j["usages"]!!.jsonArray.map { it.jsonObject["code"]!!.jsonPrimitive.content })
        assertEquals(Autorisations.intentionDecider(corps), Autorisations.intentionDecider(Autorisations.corps(accord(), "e1", choix)))
        assertTrue(Autorisations.intentionDecider(corps) != Autorisations.intentionDecider(Autorisations.corps(accord(), "e1", choix + ("presse" to true))))
    }

    @Test
    fun retirer_tout_l_accord_sans_liste_d_usages() = runTest {
        val s = FauxServeur(mapOf("POST /accords/retirer" to ReponseHttp(200, """{"decision_id":"d2","decision":"retire","qualite":"titulaire","version":3,"usages":[]}""")))
        client(s).retirerAccord(Autorisations.corpsRetrait(accord(), "e1"), cle = "k2")
        val j = Json.parseToJsonElement(s.recues.single().corps!!).jsonObject
        assertEquals(setOf("objet_code", "eleve_id"), j.keys)
        assertEquals("Votre accord est retiré.", Autorisations.libelleResultat(true))
    }

    private companion object {
        fun <T> ListSerializer(s: kotlinx.serialization.KSerializer<T>) = kotlinx.serialization.builtins.ListSerializer(s)
    }

    @Test
    fun traduction_au_choix_francais_par_defaut_et_signature_s2() {
        val a = accord()
        assertFalse(Autorisations.seSigne(a))
        assertEquals("fr", Autorisations.langueInitiale(a))
        val t = a.copy(preuveMin = "S2", traductions = listOf(TraductionAccord("en", "Photos on the website.")), languePreferee = "en")
        assertTrue(Autorisations.seSigne(t))
        assertEquals("en", Autorisations.langueInitiale(t))
        assertEquals("Photos on the website.", Autorisations.texte(t, "en"))
        assertEquals("Photos sur le site.", Autorisations.texte(t, "fr"))
        assertEquals("fr", Autorisations.langueInitiale(t.copy(languePreferee = "ar")))
    }
}
