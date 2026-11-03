          <button
            type="button"
            onClick={() => setArena((previous) => !previous)}
            disabled={isRunning || isBuilding}
            title="المسار الذي يترجم ويشغّل برنامجك: محرك الـarena (--arena) أو مساره القديم"
            className={`rounded border px-2 py-1 text-xs transition-colors disabled:opacity-40 ${
              arena
                ? "border-blue-700 bg-blue-900/40 text-blue-200"
                : "border-gray-700 text-gray-400 hover:bg-gray-800"
            }`}
            dir="ltr"
          >
            {arena ? "arena" : "legacy"}
          </button>
          <button
            type="button"
            onClick={() => void handleBuildCompiler()}
            disabled={isBuilding || isRunning}
            title="بناء المترجم من مصدره؛ يقفل مجلد target أثناء البناء"
            className="flex items-center gap-1.5 rounded border border-gray-700 px-2 py-1 text-xs text-gray-400 transition-colors hover:bg-gray-800 hover:text-white disabled:opacity-40"
          >
            <Hammer className="h-3.5 w-3.5 shrink-0" />
            <span>{isBuilding ? "جاري البناء..." : "بناء المترجم"}</span>
          </button>
